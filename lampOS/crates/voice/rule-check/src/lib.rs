//! Build-time check for voice decisions during the #10529 migration.
use quote::ToTokens;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use syn::{
    Expr,
    spanned::Spanned,
    visit::{self, Visit},
};

type Sites = BTreeMap<String, Vec<usize>>;

fn words(node: &impl ToTokens) -> String {
    node.to_token_stream().to_string()
}

fn answer(name: &str) -> bool {
    name.split('_').any(|part| {
        matches!(
            part,
            "answer" | "reply" | "response" | "sentence" | "transcript" | "spoken" | "utterance"
        )
    })
}

fn changes_answer(name: &str) -> bool {
    answer(name)
        && name.split('_').any(|p| {
            matches!(
                p,
                "suppress"
                    | "refuse"
                    | "replace"
                    | "reject"
                    | "drop"
                    | "rewrite"
                    | "discard"
                    | "withhold"
                    | "deny"
                    | "skip"
                    | "silence"
                    | "mute"
                    | "block"
                    | "cut"
                    | "cancel"
                    | "filter"
                    | "change"
                    | "hold"
            )
        })
}

fn output(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p
            .path
            .segments
            .last()
            .is_some_and(|s| answer(&s.ident.to_string()) || s.ident == "text"),
        Expr::Field(f) => answer(&words(&f.member)) || words(&f.member) == "text",
        Expr::Unary(u) => output(&u.expr),
        Expr::Paren(p) => output(&p.expr),
        _ => false,
    }
}

fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().segments.last().is_some_and(|s| s.ident == "test")
            || words(&a.meta) == "cfg (test)"
    })
}

#[derive(Default)]
struct Scan {
    function: String,
    guard: String,
    handles_answer: bool,
    sites: Sites,
}

impl Scan {
    // Match independently of line numbers, indentation and comments. A copied
    // decision consumes another entry even if it is in the same function.
    fn record(&mut self, node: &impl ToTokens, effect: &str) {
        let mut hash = Sha256::new();
        hash.update(self.guard.as_bytes());
        hash.update([0]);
        hash.update(words(node));
        let digest = format!("{:x}", hash.finalize());
        let key = format!("{} {effect} {}", self.function, &digest[..24]);
        self.sites
            .entry(key)
            .or_default()
            .push(node.span().start().line);
    }

    fn function(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let old = std::mem::replace(&mut self.function, sig.ident.to_string());
        if changes_answer(&self.function) {
            self.record(sig, "policy");
        }
        let prior = self.handles_answer;
        self.handles_answer = answer(&self.function)
            || sig
                .inputs
                .iter()
                .any(|arg| matches!(arg, syn::FnArg::Typed(t) if answer(&words(&t.pat))));
        self.visit_block(block);
        self.handles_answer = prior;
        self.function = old;
    }
}

impl<'ast> Visit<'ast> for Scan {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !test_only(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !test_only(&f.attrs) {
            self.function(&f.sig, &f.block);
        }
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !test_only(&f.attrs) {
            self.function(&f.sig, &f.block);
        }
    }

    fn visit_expr_if(&mut self, e: &'ast syn::ExprIf) {
        let old = self.guard.len();
        self.guard.push_str(" if ");
        self.guard.push_str(&words(&e.cond));
        self.visit_expr(&e.cond);
        self.visit_block(&e.then_branch);
        if let Some((_, other)) = &e.else_branch {
            self.guard.push_str(" else ");
            self.visit_expr(other);
        }
        self.guard.truncate(old);
    }

    fn visit_expr_match(&mut self, e: &'ast syn::ExprMatch) {
        let old = self.guard.len();
        self.guard.push_str(" match ");
        self.guard.push_str(&words(&e.expr));
        visit::visit_expr_match(self, e);
        self.guard.truncate(old);
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        if self.handles_answer
            && let Some(syn::Stmt::Expr(e, None)) = block.stmts.last()
            && matches!(e, Expr::Path(_) | Expr::Lit(_) | Expr::Call(_))
            && matches!(
                words(e).as_str(),
                "None" | "false" | "Ok (None)" | "String :: new ()" | "\"\""
            )
        {
            self.record(e, "silent");
        }
        visit::visit_block(self, block);
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        let old = self.guard.len();
        self.guard.push_str(" case ");
        self.guard.push_str(&words(&arm.pat));
        if let Some((_, condition)) = &arm.guard {
            self.guard.push_str(&words(condition));
        }
        if self.handles_answer && matches!(&*arm.body, Expr::Path(p) if p.path.is_ident("None")) {
            self.record(&arm.body, "silent");
        }
        visit::visit_arm(self, arm);
        self.guard.truncate(old);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        if !test_only(&item.attrs)
            && matches!(
                item.ident.to_string().as_str(),
                "RejectReason"
                    | "DecisionReason"
                    | "HoldReason"
                    | "Refusal"
                    | "DropReason"
                    | "CutReason"
                    | "SuppressionReason"
                    | "AnswerDecision"
                    | "VoiceDecision"
                    | "Reason"
            )
        {
            let old = std::mem::replace(&mut self.function, item.ident.to_string());
            for variant in &item.variants {
                self.record(variant, "reason");
            }
            self.function = old;
        }
    }

    fn visit_expr(&mut self, e: &'ast Expr) {
        match e {
            Expr::Assign(a) if output(&a.left) => self.record(e, "replace"),
            Expr::MethodCall(m)
                if output(&m.receiver)
                    && matches!(
                        m.method.to_string().as_str(),
                        "clear"
                            | "truncate"
                            | "retain"
                            | "replace"
                            | "replacen"
                            | "replace_range"
                            | "drain"
                            | "remove"
                            | "insert_str"
                            | "push_str"
                    ) =>
            {
                self.record(e, "edit")
            }
            Expr::MethodCall(m) if changes_answer(&m.method.to_string()) => {
                self.record(e, "policy")
            }
            Expr::Call(c) => {
                if let Expr::Path(p) = &*c.func
                    && p.path
                        .segments
                        .last()
                        .is_some_and(|s| s.ident == "replace" || s.ident == "take")
                    && let Some(Expr::Reference(r)) = c.args.first()
                    && output(&r.expr)
                {
                    self.record(e, "edit");
                }
                if let Expr::Path(p) = &*c.func {
                    let name = p.path.segments.last().unwrap().ident.to_string();
                    if changes_answer(&name)
                        || matches!(
                            name.as_str(),
                            "Hold"
                                | "Reject"
                                | "Rejected"
                                | "Refuse"
                                | "Suppress"
                                | "Withhold"
                                | "Discard"
                                | "Decline"
                                | "Rewrite"
                                | "Substitute"
                        )
                    {
                        self.record(e, "verdict");
                    }
                }
            }
            Expr::Path(p)
                if p.path.segments.len() > 1
                    && matches!(
                        p.path.segments.last().unwrap().ident.to_string().as_str(),
                        "Reject"
                            | "Ignore"
                            | "Ignored"
                            | "Silence"
                            | "NoAnswer"
                            | "NoReply"
                            | "Suppress"
                            | "Skip"
                            | "Refuse"
                            | "Drop"
                            | "Deny"
                    ) =>
            {
                self.record(e, "deny")
            }
            Expr::Return(_)
                if self.handles_answer
                    || self
                        .guard
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .any(answer) =>
            {
                if matches!(
                    words(e).as_str(),
                    "return"
                        | "return None"
                        | "return false"
                        | "return Ok (())"
                        | "return Ok (None)"
                        | "return String :: new ()"
                        | "return \"\""
                ) {
                    self.record(e, "silent");
                }
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }
}

fn scan(source: &str) -> syn::Result<Sites> {
    let file = syn::parse_file(source)?;
    let mut check = Scan::default();
    check.visit_file(&file);
    Ok(check.sites)
}

fn walk(root: &Path, dir: &Path, components: &BTreeSet<String>, sites: &mut Sites) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .is_some_and(|n| n == "tests" || n == "tests.rs")
        {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, components, sites);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            if components.contains(&name) {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            let found = scan(&source).unwrap_or_else(|err| panic!("{name}: {err}"));
            for (key, lines) in found {
                sites.insert(format!("{name} {key}"), lines);
            }
        }
    }
}

pub fn check(root: &Path, page: &str, old: &str) -> Vec<String> {
    let mut components = BTreeSet::new();
    let mut jobs = BTreeSet::new();
    for row in page.lines().filter(|l| l.starts_with("| `")) {
        let cols: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        assert!(
            cols.len() == 5 && cols.iter().all(|c| !c.is_empty()),
            "bad rule row {row}"
        );
        assert!(jobs.insert(cols[0]), "duplicate rule {}", cols[0]);
        let path = cols[3].trim_matches('`');
        if let Some(name) = path.strip_prefix("crates/voice/src/") {
            assert!(
                name.ends_with(".rs") && !name.contains("..") && root.join(name).is_file(),
                "invalid component {path}"
            );
            assert!(
                components.insert(name.to_owned()),
                "duplicate component {path}"
            );
        }
    }
    let mut sites = Sites::new();
    walk(root, root, &components, &mut sites);
    for key in old.lines() {
        if let Some(lines) = sites.get_mut(key) {
            lines.pop();
        }
    }
    sites
        .into_iter()
        .flat_map(|(key, lines)| lines.into_iter().map(move |n| format!("{n}: {key}")))
        .collect()
}

#[cfg(test)]
mod tests;
