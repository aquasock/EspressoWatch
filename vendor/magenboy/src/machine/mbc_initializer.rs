use alloc::boxed::Box;
use crate::{mmu::carts::*, utils::global_static_alloctor::*};

const CARTRIDGE_TYPE_ADDRESS:usize = 0x147;

pub fn initialize_mbc<'a>(program:&'a [u8], save_data:Option<&[u8]>)->Box<dyn Mbc + 'a>{
    let save_data_clone:Option<&'static mut[u8]> = if let Some(sd) = save_data{
        let buf = static_alloc_array(sd.len());
        let mut i = 0usize;
        while i < sd.len() {
            buf[i] = sd[i];
            i += 1;
        }
        Some(buf)
    }
    else{None};

    let mbc_type = program[CARTRIDGE_TYPE_ADDRESS];

    let mbc:Box<dyn Mbc + 'a> = match mbc_type{
        0x0 |
        0x8 => Box::new(Rom::new(program,false, None)),
        0x9 => Box::new(Rom::new(program, true, save_data_clone)),
        0x1 |
        0x2 => Box::new(Mbc1::new(program,false, None)),
        0x3 => Box::new(Mbc1::new(program,true, save_data_clone)),
        0xF => Box::new(Mbc3::new(program, true, None)),
        0x10 |
        0x13 => Box::new(Mbc3::new(program, true, save_data_clone)),
        0x11 |
        0x12 => Box::new(Mbc3::new(program,false,None)),
        0x19 |
        0x1A => Box::new(Mbc5::new(program, false, save_data_clone)),
        0x1B |
        0x1E => Box::new(Mbc5::new(program, true, save_data_clone)),
        _=> core::panic!("not supported cartridge: {:#X}",mbc_type)
    };

    let cart_compatibility = mbc.read_bank0(CGB_FLAG_ADDRESS as u16);
    log::info!("initialized cartridge of type: {:#X} with compatibility {:#X}", mbc_type, cart_compatibility);

    return mbc;
}
