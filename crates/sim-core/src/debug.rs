use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicEvent {
    pub cyc: u64,
    pub mask: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtoEvent {
    pub cyc: u64,
    pub bus: &'static str,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicTraceBatch {
    pub events: Vec<LogicEvent>,
    pub proto: Vec<ProtoEvent>,
    pub current_mask: u32,
    pub cycles: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugState {
    pub pc_bytes: u32,
    pub pc_words: u32,
    pub opcode: u16,
    pub mnemonic: String,
    pub sp: u16,
    pub sreg: u8,
    pub regs: [u8; 32],
    pub cycles: u64,
    pub sim_time_ms: f64,
    pub halted: bool,
    pub hit_breakpoint: Option<u32>,
    pub breakpoints: Vec<u32>,
    pub data_len: u32,
    pub sram_start: u32,
    pub history_index: usize,
    pub history_len: usize,
}

/// Disassembler ringkas untuk instruksi AVR umum agar panel Debug mudah dibaca.
pub fn disasm_avr(op: u16, next: u16, pc_word: usize) -> String {
    if op == 0x0000 {
        return "NOP".into();
    }
    if op == 0x9508 {
        return "RET".into();
    }
    if op == 0x9518 {
        return "RETI".into();
    }
    if op == 0x9478 {
        return "SEI".into();
    }
    if op == 0x94F8 {
        return "CLI".into();
    }
    if op == 0x9588 {
        return "SLEEP".into();
    }
    if op == 0x95A8 {
        return "WDR".into();
    }
    if op == 0x9409 {
        return "IJMP".into();
    }
    if op == 0x9509 {
        return "ICALL".into();
    }
    if op == 0x95C8 {
        return "LPM".into();
    }
    if op == 0xFFFF {
        return "UNDEF (0xFFFF)".into();
    }

    let rd5 = ((op >> 4) & 0x1F) as usize;
    let rr5 = (((op >> 5) & 0x10) | (op & 0x0F)) as usize;
    let rd4 = 16 + ((op >> 4) & 0x0F) as usize;
    let k8 = (((op >> 4) & 0xF0) | (op & 0x0F)) as u8;
    let io_a = (((op >> 5) & 0x30) | (op & 0x0F)) as u8;

    match op & 0xF000 {
        0x3000 => return format!("CPI r{rd4}, 0x{k8:02X}"),
        0x4000 => return format!("SBCI r{rd4}, 0x{k8:02X}"),
        0x5000 => return format!("SUBI r{rd4}, 0x{k8:02X}"),
        0x6000 => return format!("ORI r{rd4}, 0x{k8:02X}"),
        0x7000 => return format!("ANDI r{rd4}, 0x{k8:02X}"),
        0xC000 => {
            let mut off = (op & 0x0FFF) as i32;
            if off >= 2048 {
                off -= 4096;
            }
            let target = ((pc_word as i32) + 1 + off) * 2;
            return format!("RJMP 0x{target:04X}");
        }
        0xD000 => {
            let mut off = (op & 0x0FFF) as i32;
            if off >= 2048 {
                off -= 4096;
            }
            let target = ((pc_word as i32) + 1 + off) * 2;
            return format!("RCALL 0x{target:04X}");
        }
        0xE000 => return format!("LDI r{rd4}, 0x{k8:02X}"),
        _ => {}
    }

    match op & 0xFC00 {
        0x0C00 => return format!("ADD r{rd5}, r{rr5}"),
        0x1C00 => return format!("ADC r{rd5}, r{rr5}"),
        0x1800 => return format!("SUB r{rd5}, r{rr5}"),
        0x0800 => return format!("SBC r{rd5}, r{rr5}"),
        0x1400 => return format!("CP r{rd5}, r{rr5}"),
        0x0400 => return format!("CPC r{rd5}, r{rr5}"),
        0x1000 => return format!("CPSE r{rd5}, r{rr5}"),
        0x2000 => return format!("AND r{rd5}, r{rr5}"),
        0x2400 => return format!("EOR r{rd5}, r{rr5}"),
        0x2800 => return format!("OR r{rd5}, r{rr5}"),
        0x2C00 => return format!("MOV r{rd5}, r{rr5}"),
        0x9C00 => return format!("MUL r{rd5}, r{rr5}"),
        _ => {}
    }

    if (op & 0xF800) == 0xB000 {
        return format!("IN r{rd5}, 0x{io_a:02X}");
    }
    if (op & 0xF800) == 0xB800 {
        return format!("OUT 0x{io_a:02X}, r{rd5}");
    }
    if (op & 0xFE00) == 0x9800 {
        let a = (op >> 3) & 0x1F;
        let b = op & 0x07;
        return format!("CBI 0x{a:02X}, {b}");
    }
    if (op & 0xFE00) == 0x9A00 {
        let a = (op >> 3) & 0x1F;
        let b = op & 0x07;
        return format!("SBI 0x{a:02X}, {b}");
    }
    if (op & 0xFE0F) == 0x9000 {
        return format!("LDS r{rd5}, 0x{next:04X}");
    }
    if (op & 0xFE0F) == 0x9200 {
        return format!("STS 0x{next:04X}, r{rd5}");
    }
    if (op & 0xFE0F) == 0x900F {
        return format!("POP r{rd5}");
    }
    if (op & 0xFE0F) == 0x920F {
        return format!("PUSH r{rd5}");
    }
    if (op & 0xFE0F) == 0x940A {
        return format!("DEC r{rd5}");
    }
    if (op & 0xFE0F) == 0x9403 {
        return format!("INC r{rd5}");
    }
    if (op & 0xFE0E) == 0x940C {
        let target = (next as usize) * 2;
        return format!("JMP 0x{target:04X}");
    }
    if (op & 0xFE0E) == 0x940E {
        let target = (next as usize) * 2;
        return format!("CALL 0x{target:04X}");
    }
    if (op & 0xFF00) == 0x9600 {
        let r = 24 + (((op >> 4) & 0x03) as usize) * 2;
        let k = (((op >> 2) & 0x30) | (op & 0x0F)) as u8;
        return format!("ADIW r{r}, {k}");
    }
    if (op & 0xFF00) == 0x9700 {
        let r = 24 + (((op >> 4) & 0x03) as usize) * 2;
        let k = (((op >> 2) & 0x30) | (op & 0x0F)) as u8;
        return format!("SBIW r{r}, {k}");
    }
    if (op & 0xF800) == 0xF000 || (op & 0xF800) == 0xF400 {
        let clear = (op & 0x0400) != 0;
        let bit = op & 0x07;
        let mut off = ((op >> 3) & 0x7F) as i32;
        if off >= 64 {
            off -= 128;
        }
        let target = ((pc_word as i32) + 1 + off) * 2;
        let mn = match (bit, clear) {
            (0, false) => "BRCS",
            (0, true) => "BRCC",
            (1, false) => "BREQ",
            (1, true) => "BRNE",
            (2, false) => "BRMI",
            (2, true) => "BRPL",
            (4, false) => "BRLT",
            (4, true) => "BRGE",
            _ => if clear { "BRBC" } else { "BRBS" },
        };
        return format!("{mn} 0x{target:04X}");
    }
    format!("OP 0x{op:04X}")
}
