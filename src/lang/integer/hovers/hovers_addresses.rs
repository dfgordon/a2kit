use tree_sitter;
use a2_memory_map as a2memory;
use crate::lang::node_integer;
use std::collections::HashMap;
use std::format;
use num_traits::abs;

pub struct AddressHovers {
    amap: a2memory::MemoryMap,
    /// this maps an address that is part of a range to the base of that range,
    /// so the user can hover on, say, the high byte of a word and still get
    /// information on that word.
    base_map: HashMap<u16,u16>
}

const OFFSET_NAMES: [(&str,[&str;6]);4] = [
    ("word",["low byte","high byte","","","",""]),
    ("vector",["opcode","low addr","high addr","","",""]),
    ("float",["1","2","3","4","5",""]),
    ("unpacked float",["1","2","3","4","5","6"])
];

fn create_hover(addr_base: u16,offset: u16,info: &a2memory::AddressInfo,docstr: Option<(String,String)>) -> String {
    let offset_names = HashMap::from(OFFSET_NAMES);
    let addr_unsigned = addr_base as i32 + offset as i32;
    let addr_signed = addr_unsigned - 1 - u16::MAX as i32;
    let mut ans = String::new();
    if let Some(label) = &info.label {
        ans += &format!("`{}`\n\n",label);
    }
    let mut addr_type = info.typ.clone();
    if let Some(subtype) = offset_names.get(info.typ.as_str()) {
        addr_type += ", ";
        addr_type += subtype[offset as usize];
    }
    if addr_unsigned >= (1<<15) {
        ans += &format!("Special address: **{}** ({} | {} | ${:X})\n\n",addr_type,addr_unsigned,addr_signed,addr_unsigned);
    } else {
        ans += &format!("Special address: **{}** ({} | ${:X})\n\n",addr_type,addr_unsigned,addr_unsigned);
    }
    ans += &info.desc;
    ans += "\n\n";
    if let Some(ctx) = &info.ctx {
        ans += &format!("Context limitation: {}\n\n",ctx);
    }
    if let Some(note) = &info.note {
        ans += &format!("Note: {}\n\n",note);
    }
    if let Some(docstr) = docstr {
        ans += &format!("{} docstring:\n\n```\n{}\n```",docstr.0,docstr.1)
    }
    ans
}

impl AddressHovers {
    pub fn new() -> Self {
        let amap = a2memory::MemoryMap::new();
        let mut base_map = HashMap::new();
        for (addr,info) in amap.get_all() {
            let bytes = match info.typ.as_str() {
                "word" => 2,
                "vector" => 3,
                "float" => 5,
                "unpacked float" => 6,
                _ => 1
            };
            for offset in 0..bytes {
                base_map.insert(*addr + offset,*addr);
            }
        }
        Self {
            amap,
            base_map
        }
    }
    /// OK to pass out of range number; negative address will be translated if possible
    pub fn get(&self,addr: i64) -> Option<String> {
        if abs(addr) > u16::MAX as i64 {
            return None;
        }
        let addr16 = match addr >= 0 {
            true => addr as u16,
            false => (addr + 1 + u16::MAX as i64) as u16
        };
        let Some(base) = self.base_map.get(&addr16) else {
            return None;
        };
        let Some(info) = self.amap.get_one(*base as i64) else {
            return None;
        };
        let vendor_name = self.amap.get_vendor_name(*base as i64).unwrap_or("Unknown".to_string());
        let docstr = match self.amap.get_vendor_docstring(*base as i64, None, None) {
            Some(docs) => Some((vendor_name,docs)),
            None => None
        };
        Some(create_hover(*base,addr16-*base,&info,docstr))
    }
    pub fn get_from_node(&self,curs: &tree_sitter::TreeCursor,line: &str) -> Option<String> {
        let mut mul = 1;
        if curs.node().kind() == "integer" {
            let mut maybe_cmd = curs.node().prev_named_sibling();
            let maybe_prev = curs.node().prev_named_sibling();
            if let Some(prev) = maybe_prev {
                if prev.kind() == "op_unary_minus" || prev.kind() == "op_unary_plus" {
                    if let Some(parent) = prev.parent() {
                        if parent.kind()=="unary_aexpr" {
                            mul *= match prev.kind()=="op_unary_minus" { true => -1, false => 1 };
                            maybe_cmd = parent.prev_named_sibling();
                        }
                    }
                }
                if let Some(cmd) = maybe_cmd {
                    if cmd.kind()=="open_fcall" {
                        maybe_cmd = cmd.prev_named_sibling();
                    }
                }
            }
            if let Some(cmd) = maybe_cmd {
                if cmd.kind() == "statement_poke" || cmd.kind() == "fcall_peek" || cmd.kind() == "statement_call" {
                    if let Some(num) = node_integer::<i64>(&curs.node(), line) {
                        return self.get(num*mul);
                    }
                }
            }
        }
        None
    }
}