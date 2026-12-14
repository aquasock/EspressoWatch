//! Shared NMEA-0183 sentence parser for the GNSS receiver on UART1.
//!
//! This module used to be the I2C-at-`0x10` driver for the previous board's
//! receiver. On this watch the MIA-M10Q is on UART1 and `drivers::gnss` owns
//! the port and its task, while this file keeps the pure sentence parsers they
//! share: checksum validation, coordinate and UTC conversion, and the RMC, GGA
//! and GSV field decoders. Nothing here touches a bus or blocks.
//!
//! The sentence layouts follow the u-blox receiver as measured by Escapement's
//! TinyDesk port (`ports/twatchultra/main/nmea.c`): RMC carries the UTC time,
//! date, status, position and motion; GGA carries fix quality, satellites used,
//! HDOP and altitude; GSV carries each constellation's satellites in view.
//!
//! Position is only meaningful when the fix is valid: RMC status `A` for RMC
//! position and GGA quality greater than zero for GGA position. A receiver
//! without one sends empty fields or stale values, and reporting either as a
//! location would be a plausible lie.

/// A parsed time reading from RMC.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeReading {
    /// Unix seconds, UTC.
    pub unix_secs: u64,
    /// True when the receiver reports a valid fix.
    pub fix: bool,
    /// Decimal degrees, north positive. `None` without a fix.
    pub latitude: Option<f64>,
    /// Decimal degrees, east positive. `None` without a fix.
    pub longitude: Option<f64>,
    /// Speed over ground in metres per second. `None` when absent or without a fix.
    pub speed_mps: Option<f64>,
    /// Course over ground in degrees true. `None` when absent or without a fix.
    pub course_deg: Option<f64>,
}

/// A parsed GGA reading: fix quality, satellites used, HDOP, altitude and position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GgaReading {
    /// Field 6: 0 is no fix, positive values are fix types.
    pub fix_quality: u8,
    /// Field 7: satellites used in the fix, not satellites in view.
    pub sats_used: u32,
    /// Field 8: horizontal dilution of precision when present and positive.
    pub hdop: Option<f64>,
    /// Field 9: altitude above mean sea level in metres when present.
    pub altitude_m: Option<f64>,
    /// Decimal degrees, north positive. Only set when `fix_quality > 0`.
    pub latitude: Option<f64>,
    /// Decimal degrees, east positive. Only set when `fix_quality > 0`.
    pub longitude: Option<f64>,
}

/// A parsed GSV satellite-in-view count for one constellation talker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GsvReading {
    /// The talker's first two bytes, e.g. `GP`, `GL`, `GA`, `GB`.
    pub talker: [u8; 2],
    /// Field 3: satellites this constellation reports in view.
    pub in_view: u16,
}

/// One knot in metres per second, exact by definition: 1852 m / 3600 s.
const KNOTS_TO_MPS: f64 = 1852.0 / 3600.0;

/// Converts an NMEA `ddmm.mmmm` field and its hemisphere into decimal degrees.
///
/// The field is degrees and decimal minutes concatenated with no separator, and
/// the split depends on how many degree digits the coordinate has: latitude is
/// two and longitude is three, which is the only reason this takes a width.
pub fn nmea_degrees(field: &str, hemi: &str, deg_digits: usize) -> Option<f64> {
    if field.len() < deg_digits + 2 {
        return None;
    }
    let deg: f64 = field.get(..deg_digits)?.parse().ok()?;
    let min: f64 = field.get(deg_digits..)?.parse().ok()?;
    if !(0.0..60.0).contains(&min) {
        return None;
    }
    let v = deg + min / 60.0;
    Some(match hemi {
        "S" | "W" => -v,
        "N" | "E" => v,
        _ => return None,
    })
}

/// Converts a `ddmmyy` date and `hhmmss.sss` time to unix seconds.
///
/// Days are counted from the civil date rather than from a table, using Howard
/// Hinnant's algorithm, which is exact for every Gregorian date and avoids a
/// month-length table that could carry a leap-year mistake.
pub fn to_unix(date: &str, time: &str) -> Option<u64> {
    if date.len() < 6 || time.len() < 6 {
        return None;
    }
    let day: u32 = date.get(0..2)?.parse().ok()?;
    let month: u32 = date.get(2..4)?.parse().ok()?;
    let yy: u32 = date.get(4..6)?.parse().ok()?;
    let year = 2000 + yy;

    let hh: u32 = time.get(0..2)?.parse().ok()?;
    let mm: u32 = time.get(2..4)?.parse().ok()?;
    let ss: u32 = time.get(4..6)?.parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }

    // days_from_civil, with the year shifted so March is the first month.
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64;
    let mp = ((month + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    if days < 0 {
        return None;
    }
    let secs = days as u64 * 86400 + hh as u64 * 3600 + mm as u64 * 60 + ss as u64;
    Some(secs)
}

/// Validates an NMEA checksum: XOR of everything between `$` and `*`.
pub fn checksum_ok(sentence: &str) -> bool {
    let s = match sentence.strip_prefix('$') {
        Some(s) => s,
        None => return false,
    };
    let star = match s.rfind('*') {
        Some(i) => i,
        None => return false,
    };
    let body = &s[..star];
    let want = match u8::from_str_radix(s.get(star + 1..).unwrap_or("").trim(), 16) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut got = 0u8;
    for b in body.bytes() {
        got ^= b;
    }
    got == want
}

/// Parses an RMC sentence, returning the time, fix, position and motion.
///
/// Field layout: `$xxRMC,hhmmss.sss,A|V,lat,N/S,lon,E/W,speed_kn,course_deg,ddmmyy,...`
pub fn parse_rmc(sentence: &str) -> Option<TimeReading> {
    if !checksum_ok(sentence) {
        return None;
    }
    // The talker is two characters (GP, GN, GL); the sentence id follows.
    let body = sentence.strip_prefix('$')?;
    let (body, _) = body.split_once('*')?;
    let mut parts = body.split(',');
    let head = parts.next()?;
    if head.len() < 5 || !head.ends_with("RMC") {
        return None;
    }
    let time = parts.next()?;
    let status = parts.next()?;
    let lat = parts.next()?;
    let lat_h = parts.next()?;
    let lon = parts.next()?;
    let lon_h = parts.next()?;
    let speed_field = parts.next()?;
    let course_field = parts.next()?;
    let date = parts.next()?;

    let unix_secs = to_unix(date, time)?;
    let fix = status == "A";

    // A position without a fix is the receiver's last known or a zeroed field,
    // and reporting either as a location would be a plausible lie. Only a valid
    // fix yields coordinates, speed or course; an empty speed field is absent,
    // not zero, and a stationary receiver may report no course at all.
    let (latitude, longitude, speed_mps, course_deg) = if fix {
        (
            nmea_degrees(lat, lat_h, 2),
            nmea_degrees(lon, lon_h, 3),
            speed_field.parse::<f64>().ok().map(|kn| kn * KNOTS_TO_MPS),
            course_field.parse::<f64>().ok(),
        )
    } else {
        (None, None, None, None)
    };

    Some(TimeReading {
        unix_secs,
        fix,
        latitude,
        longitude,
        speed_mps,
        course_deg,
    })
}

/// Parses a GGA sentence: fix quality, satellites used, HDOP, altitude and position.
///
/// Field layout: `$xxGGA,hhmmss.sss,lat,N/S,lon,E/W,quality,sats_used,hdop,alt_m,M,...`
pub fn parse_gga(sentence: &str) -> Option<GgaReading> {
    if !checksum_ok(sentence) {
        return None;
    }
    let body = sentence.strip_prefix('$')?;
    let (body, _) = body.split_once('*')?;
    let mut parts = body.split(',');
    let head = parts.next()?;
    if head.len() < 5 || !head.ends_with("GGA") {
        return None;
    }
    let _time = parts.next()?;
    let lat = parts.next()?;
    let lat_h = parts.next()?;
    let lon = parts.next()?;
    let lon_h = parts.next()?;
    let quality = parts.next()?;
    let sats = parts.next()?;
    let hdop_field = parts.next()?;
    let alt_field = parts.next()?;

    let fix_quality: u8 = quality.parse().unwrap_or(0);
    let sats_used: u32 = sats.parse().unwrap_or(0);
    let hdop = match hdop_field.parse::<f64>() {
        Ok(v) if v > 0.0 => Some(v),
        _ => None,
    };
    let altitude_m = alt_field.parse::<f64>().ok();
    let (latitude, longitude) = if fix_quality > 0 {
        (nmea_degrees(lat, lat_h, 2), nmea_degrees(lon, lon_h, 3))
    } else {
        (None, None)
    };

    Some(GgaReading {
        fix_quality,
        sats_used,
        hdop,
        altitude_m,
        latitude,
        longitude,
    })
}

/// Parses a GSV sentence for one constellation's satellites-in-view count.
///
/// Field layout: `$xxGSV,msgs,this,in_view,prn,elev,az,snr,...`. Every message
/// in a constellation's series repeats the same in-view count, so whichever one
/// arrives may be read. The talker prefix (the two bytes before `GSV`) names the
/// constellation; the caller sums across talkers because a multi-GNSS receiver
/// reports each constellation separately.
pub fn parse_gsv(sentence: &str) -> Option<GsvReading> {
    if !checksum_ok(sentence) {
        return None;
    }
    let body = sentence.strip_prefix('$')?;
    let (body, _) = body.split_once('*')?;
    let mut parts = body.split(',');
    let head = parts.next()?;
    if head.len() < 5 || !head.ends_with("GSV") {
        return None;
    }
    let _msgs = parts.next()?;
    let _this = parts.next()?;
    let in_view_field = parts.next()?;
    let in_view: u16 = in_view_field.trim().parse().ok()?;
    if in_view > 64 {
        return None;
    }
    let b = head.as_bytes();
    Some(GsvReading {
        talker: [b[0], b[1]],
        in_view,
    })
}
