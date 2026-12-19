//! The child's socket filter: a seccomp program, written by hand in classic BPF, that lets
//! `socket(2)` and `socketpair(2)` make only `AF_UNIX`, `AF_INET`, `AF_INET6` and `AF_NETLINK`
//! sockets and fails every other family with `EAFNOSUPPORT`.
//!
//! A network namespace holds the families that are namespaced. Some are not: `AF_VSOCK` reaches
//! the hypervisor's host and its other guests from any namespace on most kernels, and families
//! such as `AF_ALG`, `AF_BLUETOOTH` or `AF_CAN` reach the kernel or devices of the host. Only the
//! four a program needs to talk over its loopback, to the namespace's own Unix sockets and to its
//! own routing tables are let through; every other family is refused by default.
//!
//! Beside it: `io_uring_setup(2)`, `io_uring_enter(2)` and `io_uring_register(2)` fail with
//! `ENOSYS`, since a ring makes sockets (`IORING_OP_SOCKET`) without the `socket(2)` call this
//! filter sees; programs fall back to ordinary calls. A call of another architecture's table (the
//! 32-bit or x32 ones on x86-64, where `socketcall(2)` hides the family) ends the process.
//!
//! It is installed between fork and exec, after `no_new_privs`, in both profiles; filters only
//! add up, so whatever the child installs after it (Chromium's own) applies as well.

/// One classic BPF instruction, laid out as the kernel's `struct sock_filter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insn {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

const LD_W_ABS: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const JEQ_K: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const JGE_K: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
const RET_K: u16 = 0x06; // BPF_RET | BPF_K

pub const RET_ALLOW: u32 = 0x7fff_0000;
pub const RET_ERRNO: u32 = 0x0005_0000;
pub const RET_KILL_PROCESS: u32 = 0x8000_0000;

/// Offsets into the kernel's `struct seccomp_data`.
const NR: u32 = 0;
const ARCH: u32 = 4;
/// The low half of the first argument (`int domain`), whichever end it sits at.
const ARG0_LOW: u32 = if cfg!(target_endian = "little") {
    16
} else {
    20
};

/// Above this, a number of the x32 table (`__X32_SYSCALL_BIT`).
const X32_BIT: u32 = 0x4000_0000;

/// What the filter is built from: the architecture and its numbers, the families let through,
/// and the errors it answers with.
#[derive(Debug, Clone, Copy)]
pub struct Table {
    pub arch: u32,
    pub socket: u32,
    pub socketpair: u32,
    pub io_uring: [u32; 3],
    pub families: [u32; 4],
    pub eafnosupport: u32,
    pub enosys: u32,
}

const fn ld(k: u32) -> Insn {
    Insn {
        code: LD_W_ABS,
        jt: 0,
        jf: 0,
        k,
    }
}
const fn jeq(k: u32, jt: u8, jf: u8) -> Insn {
    Insn {
        code: JEQ_K,
        jt,
        jf,
        k,
    }
}
const fn ret(k: u32) -> Insn {
    Insn {
        code: RET_K,
        jt: 0,
        jf: 0,
        k,
    }
}

/// The program, as the module's documentation says. Jumps count the instructions they skip.
pub fn program(t: &Table) -> Vec<Insn> {
    const FAMILY: usize = 10;
    const ALLOW: usize = 16;
    const ENOSYS: usize = 17;
    const KILL: usize = 18;
    let to = |from: usize, target: usize| (target - from - 1) as u8;
    let program = vec![
        /* 0 */ ld(ARCH),
        /* 1 */ jeq(t.arch, 0, to(1, KILL)),
        /* 2 */ ld(NR),
        /* 3 */
        Insn {
            code: JGE_K,
            jt: to(3, KILL),
            jf: 0,
            k: X32_BIT,
        },
        /* 4 */ jeq(t.socket, to(4, FAMILY), 0),
        /* 5 */ jeq(t.socketpair, to(5, FAMILY), 0),
        /* 6 */ jeq(t.io_uring[0], to(6, ENOSYS), 0),
        /* 7 */ jeq(t.io_uring[1], to(7, ENOSYS), 0),
        /* 8 */ jeq(t.io_uring[2], to(8, ENOSYS), 0),
        /* 9 */ ret(RET_ALLOW),
        /* 10 FAMILY */ ld(ARG0_LOW),
        /* 11 */ jeq(t.families[0], to(11, ALLOW), 0),
        /* 12 */ jeq(t.families[1], to(12, ALLOW), 0),
        /* 13 */ jeq(t.families[2], to(13, ALLOW), 0),
        /* 14 */ jeq(t.families[3], to(14, ALLOW), 0),
        /* 15 */ ret(RET_ERRNO | t.eafnosupport),
        /* 16 ALLOW */ ret(RET_ALLOW),
        /* 17 ENOSYS */ ret(RET_ERRNO | t.enosys),
        /* 18 KILL */ ret(RET_KILL_PROCESS),
    ];
    debug_assert_eq!(program.len(), KILL + 1);
    program
}

/// This architecture's table, where the filter knows it.
#[cfg(target_os = "linux")]
fn native() -> Option<Table> {
    let arch = if cfg!(target_arch = "x86_64") {
        0xc000_003e // AUDIT_ARCH_X86_64
    } else if cfg!(target_arch = "aarch64") {
        0xc000_00b7 // AUDIT_ARCH_AARCH64
    } else if cfg!(target_arch = "riscv64") {
        0xc000_00f3 // AUDIT_ARCH_RISCV64
    } else {
        return None;
    };
    let number = |n: libc::c_long| n as u32;
    Some(Table {
        arch,
        socket: number(libc::SYS_socket),
        socketpair: number(libc::SYS_socketpair),
        io_uring: [
            number(libc::SYS_io_uring_setup),
            number(libc::SYS_io_uring_enter),
            number(libc::SYS_io_uring_register),
        ],
        families: [
            libc::AF_UNIX,
            libc::AF_INET,
            libc::AF_INET6,
            libc::AF_NETLINK,
        ]
        .map(|f| f as u32),
        eafnosupport: libc::EAFNOSUPPORT as u32,
        enosys: libc::ENOSYS as u32,
    })
}

/// The filter, built before a fork so the child only installs it.
#[cfg(target_os = "linux")]
pub struct Filter(Vec<Insn>);

#[cfg(target_os = "linux")]
impl Filter {
    /// This architecture's filter; an architecture it does not know is an error, and nothing
    /// runs unfiltered.
    pub fn new() -> Result<Self, String> {
        native().map(|table| Self(program(&table))).ok_or_else(|| {
            format!(
                "no socket filter for {}: only x86_64, aarch64 and riscv64 are known",
                std::env::consts::ARCH
            )
        })
    }

    /// Installs it on this thread, which must have `no_new_privs`. Async-signal-safe.
    pub fn install(&self) -> std::io::Result<()> {
        #[repr(C)]
        struct Fprog {
            len: libc::c_ushort,
            filter: *const Insn,
        }
        let prog = Fprog {
            len: self.0.len() as libc::c_ushort,
            filter: self.0.as_ptr(),
        };
        // SAFETY: prctl(2) reads `prog` and the instructions it points at, which outlive the call.
        let done = unsafe {
            libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER as libc::c_ulong,
                &raw const prog,
                0,
                0,
            )
        };
        if done != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `program` on one call, as the kernel would: what it returns.
    fn run(program: &[Insn], arch: u32, nr: u32, arg0: u32) -> u32 {
        let mut data = [0u8; 64];
        data[0..4].copy_from_slice(&nr.to_ne_bytes());
        data[4..8].copy_from_slice(&arch.to_ne_bytes());
        data[ARG0_LOW as usize..ARG0_LOW as usize + 4].copy_from_slice(&arg0.to_ne_bytes());
        let (mut a, mut pc) = (0u32, 0usize);
        loop {
            let insn = program[pc];
            pc += 1;
            match insn.code {
                LD_W_ABS => {
                    let at = insn.k as usize;
                    a = u32::from_ne_bytes(data[at..at + 4].try_into().unwrap());
                }
                JEQ_K => pc += usize::from(if a == insn.k { insn.jt } else { insn.jf }),
                JGE_K => pc += usize::from(if a >= insn.k { insn.jt } else { insn.jf }),
                RET_K => return insn.k,
                code => panic!("unexpected instruction {code:#x}"),
            }
        }
    }

    const TABLE: Table = Table {
        arch: 0xc000_003e,
        socket: 41,
        socketpair: 53,
        io_uring: [425, 426, 427],
        families: [1, 2, 10, 16],
        eafnosupport: 97,
        enosys: 38,
    };

    #[test]
    fn only_unix_inet_and_netlink_sockets_are_let_through() {
        let p = program(&TABLE);
        for family in [1, 2, 10, 16] {
            assert_eq!(
                run(&p, TABLE.arch, 41, family),
                RET_ALLOW,
                "socket {family}"
            );
            assert_eq!(
                run(&p, TABLE.arch, 53, family),
                RET_ALLOW,
                "socketpair {family}"
            );
        }
        // AF_VSOCK, AF_PACKET, AF_ALG, AF_BLUETOOTH, AF_CAN, and a family no kernel has.
        for family in [40, 17, 38, 31, 29, 0, 4096] {
            assert_eq!(
                run(&p, TABLE.arch, 41, family),
                RET_ERRNO | 97,
                "socket {family}"
            );
            assert_eq!(
                run(&p, TABLE.arch, 53, family),
                RET_ERRNO | 97,
                "socketpair {family}"
            );
        }
    }

    #[test]
    fn other_calls_pass_rings_fail_and_another_table_ends_the_process() {
        let p = program(&TABLE);
        // read(2), connect(2), and execve(2) with a first argument that would be a family.
        for nr in [0, 42, 59] {
            assert_eq!(run(&p, TABLE.arch, nr, 40), RET_ALLOW, "call {nr}");
        }
        for nr in [425, 426, 427] {
            assert_eq!(run(&p, TABLE.arch, nr, 0), RET_ERRNO | 38, "io_uring {nr}");
        }
        // x32's socket(2), and i386's socketcall(2).
        assert_eq!(run(&p, TABLE.arch, X32_BIT | 41, 40), RET_KILL_PROCESS);
        assert_eq!(run(&p, 0x4000_0003, 102, 1), RET_KILL_PROCESS);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_architecture_has_a_filter() {
        assert!(Filter::new().is_ok());
    }
}
