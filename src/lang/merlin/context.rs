//! Merlin Context module used for analysis and assembly
//! 
//! This module manages containment relationships, builds docstrings, and owns a copy of the
//! assembler handbook.  There are three containment stacks:
//! 
//! 1. Scope stack - stack of `Symbol` structures, globals and macros define a scope
//! 2. Source stack - stack of `Source` structures, such as (Master (Use) (Put) (Put))
//! 3. Folding stack - stack of `Fold` structures, such as (DO (IF (ELSE (LUP))))
//! 
//! In Merlin these are allowed to interleave, e.g., a fold could start in a PUT file
//! and end in the master file.  The LSP rightly forbids this (display would be confusing),
//! so such folds are not reported to the client, even though they are calculated by the server.
//! 
//! Interleaving folds can also occur when MAC, LUP, or DUM are interrupted by a conditional.
//! The server is supposed to handle all such semantics, but will prioritize the folds that
//! are reported to the client, which may forbid such interleaves.

use std::sync::Arc;
use std::collections::HashMap;
use lsp_types as lsp;
use tree_sitter::TreeCursor;
use crate::lang::merlin::{Symbol,Symbols,Workspace,MerlinVersion,symbol_flags,ProcessorType,SourceType};
use crate::lang::merlin::settings::Settings;
use crate::lang::merlin::handbook::operations::OperationHandbook;
use crate::lang::merlin::handbook::pseudo_ops::PseudoOperationHandbook;
use crate::lang::{Document,node_text,lsp_range};
use crate::lang::server::basic_diag;

/// Actions to be applied before processing the next line.
pub struct Triggers {
    pub unset_children: bool,
    pub unset_vars: bool,
    pub push_vars: bool,
    pub pop_vars: bool,
    pub checkpoint_vars: bool,
    pub unset_pc: bool,
    pub set_pc: Option<usize>,
    pub advance_pc: Option<usize>,
    pub push_pc: bool,
    pub pop_pc: bool
}

#[derive(Clone)]
pub struct Fold {
    /// syntax node kind that started this fold
    pub kind: String,
    /// is the parent fold generating symbols
    pub parent_active: bool,
    /// is this fold generating symbols
    pub this_active: bool,
    /// is this an `END` fold
    pub is_end: bool,
    /// start of the fold
    pub start: lsp::Location,
    /// start of parent fold
    pub parent_start: Option<lsp::Location>
}

#[derive(Clone)]
pub struct Source {
    pub row: isize,
    pub col: isize,
    pub typ: SourceType,
    pub doc: Arc<Document>,
    pub line: String
}

pub struct Context {
    config: Settings,
    op_book: OperationHandbook,
    psop_book: PseudoOperationHandbook,
    xc_count: usize,
    /// Macros are allowed to have multiple entry points.
    /// This increments as they are encountered, and is reset by EOM.
    mac_entries: usize,
    /// Dummy sections are allowed to have multiple entry points.
    /// This increments as they are encountered and is reset by DEND.
    dum_entries: usize,
    /// Nested loops are not allowed in Merlin (most versions seem to fail silently),
    /// so we track them only for the sake of error analysis.
    loop_depth: usize,
    /// actions to take strictly between the lines
    pub trigs: Triggers,
    /// stack of symbols representing the current scope
    symbol_stack: Vec<Symbol>,
    /// stack of document info for include descents
    source_stack: Vec<Source>,
    /// Stack of folding ranges for any kind of fold, mainly for generating ranges for LSP.
    /// Only folds suitable for display will be kept.
    fold_stack: Vec<Fold>,
    orphaned_mac: Vec<Fold>,
    orphaned_lup: Vec<Fold>,
    orphaned_dum: Vec<Fold>,
    /// built and consumed/cleared as lines are processed
    pub running_docstring: String,
    /// helps continue analysis of fold arguments
    pub fold_just_started: bool,
}

impl Triggers {
    pub fn new() -> Self {
        Self {
            unset_pc: false,
            unset_vars: false,
            unset_children: false,
            push_pc: false,
            push_vars: false,
            pop_pc: false,
            pop_vars: false,
            checkpoint_vars: false,
            set_pc: None,
            advance_pc: None
        }
    }
}

impl Fold {
    fn new(kind: String, parent_active: bool, this_active: bool, is_end: bool, start: lsp::Location, parent_start: Option<lsp::Location>) -> Self {
        Self {
            kind,
            parent_active,
            this_active,
            is_end,
            start,
            parent_start
        }
    }
}

impl Source {
    fn new(typ: SourceType,doc: Arc<Document>) -> Self {
        Self {
            row: 0,
            col: 0,
            typ,
            doc,
            line: String::new()
        }
    }
}

impl Context {
    pub fn new() -> Self {
        log::debug!("create context");
        Self {
            config: Settings::new(),
            op_book: OperationHandbook::new(),
            psop_book: PseudoOperationHandbook::new(),
            xc_count: 0,
            mac_entries: 0,
            dum_entries: 0,
            loop_depth: 0,
            trigs: Triggers::new(),
            symbol_stack: Vec::new(),
            source_stack: Vec::new(),
            fold_stack: Vec::new(),
            orphaned_dum: Vec::new(),
            orphaned_lup: Vec::new(),
            orphaned_mac: Vec::new(),
            running_docstring: String::new(),
            fold_just_started: false
        }
    }
    pub fn reset_xc(&mut self) {
        self.xc_count = match self.config.version {
            MerlinVersion::Merlin8 => 0,
            _ => 2
        };
    }
    pub fn reset_for_pass(&mut self) {
        self.mac_entries = 0;
        self.dum_entries = 0;
        self.loop_depth = 0;
        self.trigs = Triggers::new();
        self.symbol_stack = Vec::new();
        self.source_stack = Vec::new();
        self.fold_stack = Vec::new();
        self.orphaned_dum = Vec::new();
        self.orphaned_lup = Vec::new();
        self.orphaned_mac = Vec::new();
        self.fold_just_started = false;
    }
    pub fn set_config(&mut self,config: Settings) {
        self.config = config;
    }
    pub fn get_xc(&self) -> usize {
        self.xc_count
    }
    pub fn set_xc(&mut self,xc_count: usize) {
        self.xc_count = xc_count;
    }
    /// returns conditional assembly booleans (asm,gen,is_end)
    pub fn cond_asm(&self) -> (bool,bool,bool) {
        match self.fold_stack.last() {
            Some(fold) => (
                fold.this_active && self.dum_entries == 0 || self.fold_just_started,
                fold.this_active || self.fold_just_started,
                fold.is_end
            ),
            None => (
                self.dum_entries == 0,
                true,
                false
            )
        }
    }
    /// borrow the processor operation handbook
    pub fn op_handbook(&self) -> &OperationHandbook {
        &self.op_book
    }
    /// borrow the Merlin pseudo-operation handbook
    pub fn psop_handbook(&self) -> &PseudoOperationHandbook {
        &self.psop_book
    }
    /// Borrow the line currently being analyzed.
    /// The line may start with a parsing hint prefix.
    /// Panics if source_stack is empty.
    pub fn line(&self) -> &str {
        &self.source_stack.last().unwrap().line
    }
    /// Set the line currently being analyzed, `term` can be empty.
    /// Do not strip the parsing hint prefix.
    /// Panics if source_stack is empty.
    pub fn set_line(&mut self, line: String, term: &str) {
        self.source_stack.last_mut().unwrap().line = [line,term.to_string()].concat()
    }
    /// frequently used node data (range,text), panics if source_stack is empty
    pub fn node_spec(&self,node: &tree_sitter::Node) -> (lsp::Range,String) {
        (lsp_range(node.range(),self.row(),self.col()) , node_text(node,&self.line()))
    }
    /// case insensitive match to text, panics if source_stack is empty
    pub fn node_match(&self,node: &tree_sitter::Node,test: &str) -> bool {
        node_text(node,&self.line()).to_uppercase() == test.to_uppercase()
    }
    /// row in the current source string
    pub fn row(&self) -> isize {
        match self.source_stack.last() {
            Some(src) => src.row,
            None => 0
        }
    }
    /// column in the current source string, usually 0, but can be negative
    /// for a line that begins with a parser hint.
    pub fn col(&self) -> isize {
        match self.source_stack.last() {
            Some(src) => src.col,
            None => 0
        }
    }
    /// get parameters of the current source string
    pub fn curr_source(&self) -> Option<Source> {
        self.source_stack.last().cloned()
    }
    /// push information about a source string onto the source stack
    pub fn enter_source(&mut self,typ: SourceType,doc: Arc<Document>) {
        self.source_stack.push(Source::new(typ,doc));
    }
    /// return to the previous source string, restoring parameters
    pub fn exit_source(&mut self) -> Option<Source> {
        self.source_stack.pop()
    }
    /// Enter or exit a folding range.
    /// 
    /// This function handles both calculating folding ranges for the editor client,
    /// and setting flags. The "active" flag is determined by DO, IF, ELSE, and FIN.
    /// In particular, it is not affected by DUM or MAC.
    /// 
    /// When a fold is opened, the type of fold along with the current flags are used
    /// to set the new flags. The active flag is the only one that lives on the fold
    /// stack, the others are essentially global booleans, although for analysis purposes
    /// we track them using a counter.
    /// 
    /// When a fold is closed, it may close multiple folding ranges,
    /// which are added to the return vector.
    /// Closing a fold also means popping the fold stack, which naturally restores
    /// the active flag. Conditional folds have to be worked out unconditionally.
    /// Other kinds (DUM, LUP, MAC) are dropped if display would be too complicated.
    /// This does not compromise the accuracy of the flags.
    /// 
    /// kind is the syntax tree node kind.
    /// Panics if the kind is not a folding kind.
    /// Fold starters are END, DUM, DO, IF, ELSE, LUP, MAC
    /// Fold enders are ELSE, FIN, --^, DEND, EOM.
    /// N.b. ELSE both starts and ends, END actually starts.
    /// Both EOM and DEND can produce multiple folding ranges.
    pub fn folding_range(&mut self, kind: &str, rng: lsp::Range, loc: lsp::Location, arg: i64, diagnostics: Option<&mut Vec<lsp::Diagnostic>>) -> Vec<lsp::FoldingRange> {
        // The caller is expected to filter on kind before this is called, so we can afford to do some unconditional setup work.
        let mut ans = Vec::new();
        // The start_locs are used to define the folding ranges at the end.
        // This is a vector because EOM closes all MAC, and DEND closes all DUM.
        let mut start_locs = Vec::new();
        let mut diag = Vec::new();
        let (grand_active,parent_active,parent_is_end,parent_start) = match self.fold_stack.last() {
            Some(fold) => (fold.parent_active,fold.this_active,fold.is_end,Some(fold.start.clone())),
            None => (true,true,false,None)
        };
        if parent_is_end {
            return ans;
        }
        let curr_rng = loc.range.clone();
        let curr_uri = loc.uri.clone();
        let fold_depth = self.fold_stack.len();
        match kind {

            // Fold Openers

            "psop_end" => if parent_active {
                self.open_orphans(vec!["psop_dum","psop_lup","psop_mac"]);
                self.fold_stack.push(Fold::new(kind.to_string(),true,false,true,loc,parent_start))
            },
            "psop_do" | "psop_if" => {
                self.open_orphans(vec!["psop_dum","psop_lup","psop_mac"]);
                self.fold_stack.push(Fold::new(kind.to_string(),parent_active,arg!=0 && parent_active,false,loc,parent_start))
            },
            "psop_else" => {
                let d1 = basic_diag(rng,"unmatched ELSE",lsp::DiagnosticSeverity::ERROR);
                self.open_orphans(vec!["psop_dum","psop_lup","psop_mac"]);
                if let Some(prev) = self.fold_stack.last() {
                    if ["psop_do","psop_if","psop_else"].contains(&prev.kind.as_str()) {
                        start_locs.push(prev.start.clone());
                        self.close_one_fold(&mut diag);
                        self.fold_stack.push(Fold::new(
                            kind.to_string(),
                            grand_active,
                            grand_active && !parent_active,
                            false,
                            loc,
                            parent_start
                        ));
                    } else {
                        diag.push(d1);
                    }
                } else {
                    diag.push(d1);
                }
            },
            "psop_dum" => {
                self.dum_entries += if parent_active {1} else {0};
                self.fold_stack.push(Fold::new(kind.to_string(),parent_active,parent_active,false,loc,parent_start))
            },
            "psop_lup" => {
                self.loop_depth += if parent_active {1} else {0};
                if parent_active && self.loop_depth > 1 {
                    diag.push(basic_diag(rng,"nested loops are not allowed",lsp::DiagnosticSeverity::ERROR));
                }
                self.fold_stack.push(Fold::new(kind.to_string(),parent_active,parent_active,false,loc,parent_start))
            },
            "psop_mac" => {
                self.mac_entries += if parent_active {1} else {0};
                for fold in self.fold_stack.iter().rev() {
                    if fold.kind=="psop_do" || fold.kind=="psop_if" || fold.kind=="psop_dum" || fold.kind=="psop_else" {
                        let effect = fold.kind[5..].to_string().to_uppercase();
                        diag.push(basic_diag(rng,&format!("MAC enclosed in {} is unnecessary and invites trouble",effect),lsp::DiagnosticSeverity::WARNING));
                    }
                }
                self.fold_stack.push(Fold::new(kind.to_string(),parent_active,parent_active,false,loc,parent_start))
            },

            // Fold Closers

            "psop_fin" => {
                let d1 = basic_diag(rng, "unmatched FIN",lsp::DiagnosticSeverity::ERROR);
                self.open_orphans(vec!["psop_dum","psop_lup","psop_mac"]);
                if let Some(prev) = self.fold_stack.last() {
                    if ["psop_do","psop_if","psop_else"].contains(&prev.kind.as_str()) {
                        start_locs.push(prev.start.clone());
                        self.close_one_fold(&mut diag);
                    } else {
                        diag.push(d1);
                    }
                } else {
                    diag.push(d1);
                }
            },
            "psop_end_lup" => {
                self.open_orphans(vec!["psop_dum","psop_mac"]);
                if parent_active && self.loop_depth > 0 {
                    self.loop_depth -= 1;
                } else if parent_active && self.loop_depth == 0 {
                    diag.push(basic_diag(rng, "unmatched end of loop",lsp::DiagnosticSeverity::ERROR));
                }
                if let Some(prev) = self.fold_stack.last() {
                    if prev.kind == "psop_lup" {
                        start_locs.push(prev.start.clone());
                        self.close_one_fold(&mut diag);
                    }
                }
                start_locs.append(&mut self.close_orphans("psop_lup",parent_active,&parent_start));
            },
            "psop_eom" => {
                self.open_orphans(vec!["psop_dum","psop_lup"]);
                if parent_active && self.mac_entries > 0 {
                    self.mac_entries = 0;
                } else if parent_active && self.mac_entries == 0 {
                    diag.push(basic_diag(rng, "unmatched end of macro (EOM terminates all preceding MAC)",lsp::DiagnosticSeverity::ERROR));
                }
                while let Some(prev) = self.fold_stack.last() {
                    if prev.kind == "psop_mac" {
                        start_locs.push(prev.start.clone());
                        self.close_one_fold(&mut diag);
                    } else {
                        break;
                    }
                }
                start_locs.append(&mut self.close_orphans("psop_mac",parent_active,&parent_start));
            },
            "psop_dend" => {
                self.open_orphans(vec!["psop_lup","psop_mac"]);
                if parent_active && self.dum_entries > 0 {
                    self.dum_entries = 0;
                } else if parent_active && self.dum_entries == 0 {
                    diag.push(basic_diag(rng, "unmatched DEND (DEND terminates all preceding DUM)",lsp::DiagnosticSeverity::ERROR));
                }
                while let Some(prev) = self.fold_stack.last() {
                    if prev.kind == "psop_dum" {
                        start_locs.push(prev.start.clone());
                        self.close_one_fold(&mut diag);
                    } else {
                        break;
                    }
                }
                start_locs.append(&mut self.close_orphans("psop_dum",parent_active,&parent_start));
            },
            _ => panic!("unexpected folding range kind")
        };

        self.fold_just_started = self.fold_stack.len() > fold_depth;
        for start_loc in start_locs {
            if start_loc.uri != curr_uri {
                let info = vec![lsp::DiagnosticRelatedInformation {
                    location: start_loc,
                    message: "fold starts here".to_string()
                }];
                let d1 = lsp::Diagnostic::new(curr_rng,Some(lsp::DiagnosticSeverity::WARNING),None,None,
                    "fold starts in another document".to_string(),Some(info),None);
                diag.push(d1);
            } else if curr_rng.start.line > start_loc.range.start.line && curr_rng.start.line > 0 {
                ans.push(lsp::FoldingRange {
                    start_line: start_loc.range.start.line,
                    end_line: curr_rng.start.line - 1,
                    start_character: None,
                    end_character: None,
                    kind: None,
                    collapsed_text: None
                });
            }
        }
        if let Some(diagnostics) = diagnostics {
            diagnostics.append(&mut diag);
        }
        ans
    }
    /// fill diagnostics and possibly the END fold upon reaching end of document
    pub fn close_all_folds(&mut self, doc: Arc<Document>,
        diagnostic_set: &mut HashMap<String,Vec<lsp::Diagnostic>>,
        folding_set: &mut HashMap<String,Vec<lsp::FoldingRange>>) {
        
        let line_count = doc.text.lines().count() as u32;
        let end_line = match line_count > 0 {
            true => line_count -1,
            false => 0
        };
        let mut add_to_diag_set = |diag,fold: Fold| {
            if let Some(v) = diagnostic_set.get_mut(fold.start.uri.as_str()) {
                v.push(diag);
            } else {
                diagnostic_set.insert(fold.start.uri.to_string(),vec![diag]);
            }
        };
        let end_loc = lsp::Location::new(doc.uri.clone(), lsp::Range::new(
            lsp::Position::new(end_line,0),
            lsp::Position::new(end_line,0)));
        if let Some(severity) = self.config.flag.unclosed_folds {
            while let Some(orphan) = self.orphaned_dum.pop() {
                let d = basic_diag(orphan.start.range,"DUM is never closed",severity);
                add_to_diag_set(d,orphan);
            }
            while let Some(orphan) = self.orphaned_lup.pop() {
                let d = basic_diag(orphan.start.range,"LUP is never closed",severity);
                add_to_diag_set(d,orphan);
            }
            while let Some(orphan) = self.orphaned_mac.pop() {
                let d = basic_diag(orphan.start.range,"MAC is never closed",severity);
                add_to_diag_set(d,orphan);
            }
        }
        while let Some(fold) = self.fold_stack.pop() {
            let mut new_diag = None;
            if fold.is_end {
                let new_fold = lsp::FoldingRange {
                    start_line: fold.start.range.start.line,
                    end_line: end_loc.range.start.line,
                    start_character: None,
                    end_character: None,
                    kind: None,
                    collapsed_text: None
                };
                let rng = lsp::Range::new(lsp::Position::new(fold.start.range.start.line+1,0),end_loc.range.end);
                new_diag = Some(lsp::Diagnostic::new(rng,
                    Some(lsp::DiagnosticSeverity::HINT),None,None,"assembly disabled by END".to_string(),
                    None,Some(vec![lsp::DiagnosticTag::UNNECESSARY])));
                if fold.start.uri == end_loc.uri {
                    if let Some(v) = folding_set.get_mut(fold.start.uri.as_str()) {
                        v.push(new_fold);
                    } else {
                        folding_set.insert(fold.start.uri.to_string(),vec![new_fold]);
                    }
                }
            } else if self.config.flag.unclosed_folds.is_some() {
                new_diag = Some(basic_diag(fold.start.range, "folding range is never closed",self.config.flag.unclosed_folds.unwrap()));
            }
            if let Some(diag) = new_diag {
                add_to_diag_set(diag,fold);
            }
        }
    }
    /// Pop specified node kinds. We are deliberately orphaning folds that are blocking
    /// a more important fold from closing. Analysis is still correct, and even the
    /// client's folds can still be recovered in some cases, see `close_orphans`.
    /// Should never be needed for the first priority folds (DO, IF, ELSE).
    fn open_orphans(&mut self,node_kinds: Vec<&str>) {
        while let Some(fold) = self.fold_stack.pop() {
            if node_kinds.contains(&fold.kind.as_str()) {
                if fold.this_active {
                    match fold.kind.as_str() {
                        "psop_dum" => self.orphaned_dum.push(fold),
                        "psop_lup" => self.orphaned_lup.push(fold),
                        "psop_mac" => self.orphaned_mac.push(fold),
                        _ => continue
                    };
                }
            } else {
                self.fold_stack.push(fold);
                break;
            }
        }
    }
    /// This returns empty unless node_kind is psop_dum, psop_lup, or psop_mac and parent_active.
    /// In those cases, Merlin semantics are such that we can assume any active
    /// opener is closed by the corresponding closer.
    /// If the opening and closing folds have the same parent fold, the starting
    /// location is returned in the vector, so the caller can save the range.
    /// If not, there is an interleave that most clients will not
    /// handle, and therefore that starting location is dropped with the orphan.
    fn close_orphans(&mut self, node_kind: &str, parent_active: bool, parent_start: &Option<lsp::Location>) -> Vec<lsp::Location> {
        // assume only active openers were put on the orphan stacks
        let mut ans = Vec::new();
        if !parent_active {
            return ans;
        }
        let (max_iters, stack) = match node_kind {
            "psop_dum" => (100,&mut self.orphaned_dum),
            "psop_lup" => (1,&mut self.orphaned_lup),
            "psop_mac" => (100,&mut self.orphaned_mac),
            _ => return ans
        };
        // pop unconditionally, but only put some on the fold list
        let mut iters = 0;
        while let Some(opener) = stack.pop() {
            if opener.parent_start == *parent_start {
                ans.push(opener.start)
            }
            iters += 1;
            if iters >= max_iters {
                break;
            }
        }
        ans
    }
    /// Pop the fold stack and apply dimming effect to the folding range if necessary.
    pub fn close_one_fold(&mut self, diagnostics: &mut Vec<lsp::Diagnostic>) {
        if let Some(fold) = self.fold_stack.pop() {
            // This logic dims if inactive, unless the parent is inactive.
            // This is because an inactive parent will also dim.
            if !fold.this_active && fold.parent_active {
                let message = match fold.kind.as_str() {
                    "psop_do" => "assembly disabled by DO",
                    "psop_if" => "assembly disabled by IF",
                    "psop_else" => "assembly disabled by ELSE",
                    "psop_end" => "assembly disabled by END",
                    _ => return
                };
                let rng = lsp::Range::new(
                    lsp::Position::new(fold.start.range.start.line+1,0),
                    lsp::Position::new(self.row() as u32,0)
                );
                diagnostics.push(lsp::Diagnostic::new(rng,
                    Some(lsp::DiagnosticSeverity::HINT),None,None,message.to_string(),
                    None,Some(vec![lsp::DiagnosticTag::UNNECESSARY])));
            }
        }
    }
    
    /// advance the row in the current source strings
    pub fn next_row(&mut self) {
        if let Some(src) = self.source_stack.last_mut() {
            src.row += 1;
            self.fold_just_started = false;
        }
    }
    /// adjust the column (0 for normal line, -2 for adjusted line, assuming LSP default position encoding)
    pub fn set_col(&mut self,new_offset: isize) {
        if let Some(src) = self.source_stack.last_mut() {
            src.col = new_offset;
        }
    }
    /// borrow symbol defining current scope
    pub fn curr_scope(&self) -> Option<&Symbol> {
        match self.symbol_stack.last() {
            Some(sym) => Some(sym),
            None => None
        }
    }
    /// borrow symbol defining current scope
    pub fn curr_scope_mut(&mut self) -> Option<&mut Symbol> {
        match self.symbol_stack.last_mut() {
            Some(sym) => Some(sym),
            None => None
        }
    }
    fn merge_macro(symbols: &mut Symbols,popped: Symbol) {
        if let Some(main) = symbols.macros.get_mut(&popped.name) {
            main.defining_code = popped.defining_code.clone();
            for (child_txt,child_sym) in popped.children {
                main.children.insert(child_txt,child_sym);
            }
            for dependency_txt in popped.dependencies {
                main.dependencies.insert(dependency_txt);
            }
        }
    }
    fn merge_global(symbols: &mut Symbols,popped: Symbol) {
        if let Some(main) = symbols.globals.get_mut(&popped.name) {
            for (child_txt,child_sym) in popped.children {
                main.children.insert(child_txt,child_sym);
            }
        }
    }
    /// Push the current line onto all current macro scopes.
    pub fn push_macro_line(&mut self) {
        let line = self.line().to_owned();
        for sym in self.symbol_stack.iter_mut().rev() {
            if sym.flags & symbol_flags::MAC == 0 {
                return;
            }
            if let Some(code) = &mut sym.defining_code {
                *code += &line;
            } else {
                sym.defining_code = Some(line.clone())
            }
        }
    }
    /// Push dependency (nested or referenced macro) onto all current macro scopes.
    /// This is needed to work out whether a macro is referenced indirectly.
    pub fn push_dependency(&mut self,label: &str) {
        for sym in self.symbol_stack.iter_mut().rev() {
            if sym.flags & symbol_flags::MAC == 0 {
                return;
            }
            sym.add_dependency(label);
        }
    }
    /// Push clone of symbol onto the scope stack.
    /// Symbol is only pushed if it is a macro or non-external global.
    /// If we are pushing a global, this function will call `exit_scope` to get out of the
    /// previous global scope, if necessary.
    /// In Merlin, global scopes are never nested, and cannot exist within a macro scope.
    /// Moreover, an equivalence establishes a global scope in all Merlin versions.
    pub fn enter_scope(&mut self,name: &str,symbols: &mut Symbols) {
        let maybe_global = symbols.globals.get(name);
        if let Some(glob) = maybe_global {
            if glob.flags & symbol_flags::EXT > 0 {
                return;
            }
        }
        log::trace!("enter scope {}",name);
        let needs_exit = match (maybe_global.is_some(),self.symbol_stack.last()) {
            (true,Some(test)) => test.flags & symbol_flags::MAC == 0,
            _ => false
        };
        if needs_exit {
            self.exit_scope(symbols);
        }
        match symbols.globals.get(name) { Some(sym) => {
            self.symbol_stack.push(sym.clone());
        } _ => { match symbols.macros.get(name) { Some(sym) => {
            self.symbol_stack.push(sym.clone());
        } _ => {}}}}
    }
    /// Remove symbols from the scope stack, and merge changes with main store.
    /// In Merlin, EOM exits all prior macro scopes, so this can pop multiple scopes at once.
    pub fn exit_scope(&mut self,symbols: &mut Symbols) -> Option<String> {
        if let Some(sym) = self.symbol_stack.pop() {
            log::trace!("exit scope {}",&sym.name);
            let is_macro = sym.flags & symbol_flags::MAC > 0;
            if is_macro {
                let mut outermost = sym.name.to_owned();
                Self::merge_macro(symbols,sym);
                while let Some(test) = self.symbol_stack.last() {
                    if test.flags & symbol_flags::MAC > 0 {
                        if let Some(curr) = self.symbol_stack.pop() {
                            outermost = curr.name.to_owned();
                            Self::merge_macro(symbols, curr);
                        }
                    } else {
                        break;
                    }
                }
                if let Some(outer) = symbols.macros.get(&outermost) {
                    if let Ok(maybe) = symbols.detect_all_duplicates_in_macro(outer) {
                        if let Some(mess) = maybe {
                            return Some(format!("duplicates found while closing scope: {}",mess));
                        }
                    }
                }
            } else {
                Self::merge_global(symbols, sym);
            }
        }
        None
    }
    pub fn curr_proc(&self) -> ProcessorType {
        match self.xc_count {
            0 => ProcessorType::_6502,
            1 => ProcessorType::_65c02,
            _ => match self.config.version {
                MerlinVersion::Merlin8 => ProcessorType::_65802,
                _ => ProcessorType::_65c816
            }
        }
    }
    pub fn merlin_version(&self) -> MerlinVersion {
        self.config.version.clone()
    }
    pub fn case_sensitivity(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.case_sensitive
    }
    pub fn unused_macros_setting(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.unused_macros
    }
    pub fn unused_macros_in_context_setting(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.unused_macros_in_context
    }
    pub fn unused_labels_setting(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.unused_labels
    }
    pub fn unused_labels_in_context_setting(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.unused_labels_in_context
    }
    pub fn dup_mac_locs(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.dup_mac_locs
    }
    pub fn missing_entries(&self) -> Option<lsp::DiagnosticSeverity> {
        self.config.flag.missing_entries
    }
    pub fn linker_threshold(&self) -> f64 {
        self.config.linker.detect
    }
	/// Helper for descent callbacks
	/// * param `curs` expected to be on a PUT or USE pseudo-op node
	/// * returns (source type,document) to descend into
    pub fn prepare_to_descend(&mut self, curs: &TreeCursor, ws: &Workspace) -> Option<(SourceType,Arc<Document>)> {
		if self.source_stack.len() != 1 {
            log::debug!("do not descend, recursive");
			return None;
		}
		let mut new_typ = SourceType::Master;
		if curs.node().kind() == "psop_put" {
			new_typ = SourceType::Put;
        }
		if curs.node().kind() == "psop_use" {
			new_typ = SourceType::Use;
        }
		if !["psop_put", "psop_use"].contains(&curs.node().kind()) {
            log::debug!("do not descend, wrong node type {}",curs.node().kind());
			return None;
		}
        let doc_uris = ws.get_include_doc(&curs.node(), self.line());
        if doc_uris.len() != 1 {
            log::debug!("do not descend, no distinct match ({})",doc_uris.len());
            return None;
        }
        for doc in &ws.docs {
            if doc.uri == doc_uris[0] {
                return Some((new_typ,Arc::new(doc.to_owned())));
            }
        }
        log::debug!("do not descend, no checkpointed document found");
        return None;
	}
    pub fn is_include(&self) -> bool {
        if let Some(src) = self.curr_source() {
            return match src.typ {
                SourceType::Put | SourceType::Use => true,
                _ => false
            };
        }
        false
    }
}
