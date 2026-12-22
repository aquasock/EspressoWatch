//! Starting a program from a path: `#!` scripts and the argument blob.
//!
//! Both ways a program is started -- `sys_spawn` for a userland parent and the
//! kernel fallback shell's `spawn_child` -- come through [`prepare`], so a
//! script runs by name from either, the way Linux's `execve` hands a `#!` file
//! to `binfmt_script`.

use crate::fs::elf::{self, LoadedElf};
use crate::fs::exec_args::{parse_shebang, SHEBANG_MAX};
use crate::prelude::*;
use crate::vfs::{self, OpenFlags};

/// A program loaded into a slot with its argument blob written.
pub struct Prepared {
    pub loaded: LoadedElf,
    /// The child's task argument: the blob's address.
    pub args_ptr: usize,
    /// The file actually loaded: `path`, or a script's interpreter.
    pub image: String,
}

/// Reads up to `SHEBANG_MAX` bytes from the start of `path`.
fn head(path: &str, buf: &mut [u8; SHEBANG_MAX]) -> KResult<(usize, bool)> {
    let fd = vfs::open(path, OpenFlags::RDONLY)?;
    let mut n = 0usize;
    let mut eof = false;
    while n < buf.len() {
        match vfs::read(fd, &mut buf[n..]) {
            Ok(0) => {
                eof = true;
                break;
            }
            Ok(k) => n += k,
            Err(e) => {
                let _ = vfs::close(fd);
                return Err(e);
            }
        }
    }
    let _ = vfs::close(fd);
    Ok((n, eof))
}

/// Loads `path` (or, for a `#!` script, its interpreter) with `argv` and
/// `envp`. `argv` must not be empty. The interpreter must be an ELF: a script
/// naming another script is refused as not executable.
pub fn prepare(path: &str, argv: &[&str], envp: &[&str]) -> KResult<Prepared> {
    let mut buf = [0u8; SHEBANG_MAX];
    let (n, eof) = head(path, &mut buf)?;
    let script = match parse_shebang(&buf[..n], eof) {
        None => None,
        Some(Err(())) => return Err(KError::Corrupt),
        Some(Ok((interp, arg))) => {
            let interp = core::str::from_utf8(interp).map_err(|_| KError::Corrupt)?;
            let arg = match arg {
                Some(a) => Some(core::str::from_utf8(a).map_err(|_| KError::Corrupt)?),
                None => None,
            };
            Some((String::from(interp), arg.map(String::from)))
        }
    };

    let (image, loaded, new_argv): (String, LoadedElf, Option<Vec<&str>>) = match &script {
        None => (String::from(path), elf::load_elf(path)?, None),
        Some((interp, arg)) => {
            let loaded = elf::load_elf(interp)?;
            let mut v: Vec<&str> = Vec::with_capacity(argv.len() + 2);
            v.push(interp.as_str());
            if let Some(a) = arg {
                v.push(a.as_str());
            }
            v.push(path);
            v.extend_from_slice(&argv[1..]);
            (interp.clone(), loaded, Some(v))
        }
    };
    let final_argv: &[&str] = new_argv.as_deref().unwrap_or(argv);
    match elf::write_args(&loaded, final_argv, envp) {
        Ok(args_ptr) => Ok(Prepared {
            loaded,
            args_ptr,
            image,
        }),
        Err(e) => {
            // Nothing owns the image yet, so the slot is ours to drop.
            crate::mm::psram_exec::slot_free(loaded.slot);
            Err(e)
        }
    }
}
