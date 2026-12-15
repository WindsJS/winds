//! `@if`, `@switch`, `@for`, `@await`, `@render` and `@snippet`.

use winds_syntax::js;
use winds_syntax::{AwaitBlock, ForBlock, IfBlock, Node, RenderTag, SnippetBlock, Span, SwitchBlock};

use super::Gen;
use super::code::{Code, Mark};
use super::expr::{is_ident, split_call};
use super::tree::Ns;

impl<'a> Gen<'a> {
    pub(super) fn block(&mut self, node: &'a Node, var: &str, ns: Ns, b: &mut Code) {
        match node {
            Node::If(x) => self.if_block(x, var, ns, b),
            Node::For(x) => self.for_block(x, var, ns, b),
            Node::Switch(x) => self.switch_block(x, var, ns, b),
            Node::Await(x) => self.await_block(x, var, ns, b),
            Node::Render(x) => self.render_tag(x, var, b),
            Node::Element(el) => self.dynamic_component(el, var, b),
            _ => {}
        }
    }

    fn if_block(&mut self, x: &'a IfBlock, var: &str, ns: Ns, b: &mut Code) {
        self.open(b, "if_block", var);
        b.s("() => ");
        let mut other = None;
        for (i, br) in x.branches.iter().enumerate() {
            match br.test {
                Some(t) => {
                    b.s("(").src(self.src, t).s(&format!(") ? {i} : "));
                }
                None => other = Some(i),
            }
        }
        b.s(&other.map_or("-1".to_string(), |i| i.to_string())).s(", [");
        for br in &x.branches {
            self.branch(&br.body, ns, b);
            b.s(", ");
        }
        b.s("]");
        self.close(b);
    }

    fn switch_block(&mut self, x: &'a SwitchBlock, var: &str, ns: Ns, b: &mut Code) {
        self.open(b, "if_block", var);
        b.s("() => { const $$s = (").src(self.src, x.subject).s("); return ");
        let mut default = None;
        for (i, c) in x.cases.iter().enumerate() {
            if c.tests.is_empty() {
                default = Some(i);
                continue;
            }
            b.s("(");
            for (j, t) in c.tests.iter().enumerate() {
                if j > 0 {
                    b.s(" || ");
                }
                b.s("$$s === (").src(self.src, *t).s(")");
            }
            b.s(&format!(") ? {i} : "));
        }
        b.s(&default.map_or("-1".to_string(), |i| i.to_string())).s("; }, [");
        for c in &x.cases {
            self.branch(&c.body, ns, b);
            b.s(", ");
        }
        b.s("]");
        self.close(b);
    }

    fn for_block(&mut self, x: &'a ForBlock, var: &str, ns: Ns, b: &mut Code) {
        let item = x.item.of(self.src);
        if !is_ident(item) {
            return self.err(
                "W0303",
                "`@for` needs a plain name for the item",
                x.item,
                Some("Write `@for (user of users)` and use `user.name` inside."),
            );
        }
        let sels = self.selectors(x);
        let mut names = Vec::with_capacity(sels.len());
        for (_, spans) in &sels {
            let v = self.var("sel");
            b.s(&format!("const {v} = $.selector(() => (")).src(self.src, spans[0]).s("));\n");
            names.push(v);
        }
        self.open(b, "each", var);
        b.s("() => (").src(self.src, x.list).s("), ");
        match x.key {
            Some(k) => {
                b.s("(").src(self.src, x.item);
                if let Some(i) = x.index {
                    b.s(", ").src(self.src, i);
                }
                b.s(") => (").src(self.src, k).s("), ");
            }
            None => {
                b.s("null, ");
            }
        }
        let mut head = Code::default();
        head.s("(").mark(self.src, x.item, Mark::Value);
        let mut scope = vec![(item.to_string(), Mark::Value)];
        if let Some(i) = x.index {
            head.s(", ").mark(self.src, i, Mark::Value);
            scope.push((i.of(self.src).to_string(), Mark::Value));
        }
        head.s(")");
        self.scopes.push(scope);
        let body = self.arrow(&x.body, ns, head, true);
        self.scopes.pop();
        match body {
            Some(mut f) => {
                for ((_, spans), v) in sels.iter().zip(&names) {
                    for &s in spans {
                        f.replace_src(s, &format!("{v}.v"));
                    }
                }
                b.append(f)
            }
            None => b.s("null"),
        };
        if let Some(e) = &x.empty {
            b.s(", ");
            self.branch(e, ns, b);
        }
        if !names.is_empty() {
            b.s(if x.empty.is_none() { ", null, [" } else { ", [" }).s(&names.join(", ")).s("]");
        }
        self.close(b);
    }

    fn await_block(&mut self, x: &'a AwaitBlock, var: &str, ns: Ns, b: &mut Code) {
        self.open(b, "await_block", var);
        b.s("() => (").src(self.src, x.promise).s("), ");
        self.branch(&x.pending, ns, b);
        b.s(", ");
        self.bound_branch(x.then.as_ref(), ns, b);
        b.s(", ");
        self.bound_branch(x.catch.as_ref(), ns, b);
        self.close(b);
    }

    fn bound_branch(&mut self, br: Option<&'a (Option<Span>, Vec<Node>)>, ns: Ns, b: &mut Code) {
        let Some((binding, body)) = br else {
            b.s("null");
            return;
        };
        let mut head = Code::default();
        head.s("(");
        let mut scope = Vec::new();
        if let Some(sp) = binding {
            let name = sp.of(self.src);
            if !is_ident(name) {
                self.err("W0303", "`@then`/`@catch` need a plain name", *sp, Some("Write `@then (user)`."));
            }
            head.mark(self.src, *sp, Mark::Value);
            scope.push((name.to_string(), Mark::Value));
        }
        head.s(")");
        self.scopes.push(scope);
        let f = self.arrow(body, ns, head, true);
        self.scopes.pop();
        match f {
            Some(f) => b.append(f),
            None => b.s("null"),
        };
    }

    fn render_tag(&mut self, r: &RenderTag, var: &str, b: &mut Code) {
        let bytes = self.src.as_bytes();
        let Some((callee, args)) = split_call(bytes, r.expr.start as usize, r.expr.end as usize) else {
            return self.err("W0214", "`@render` needs a call", r.expr, Some("Write `@render row(item)`."));
        };
        self.open(b, "render", var);
        b.s("() => ").src(self.src, callee).s(", [");
        for a in args {
            b.s("() => (").src(self.src, a).s("), ");
        }
        b.s("]");
        self.close(b);
    }

    pub(super) fn snippet(&mut self, s: &'a SnippetBlock, ns: Ns, out: &mut Code) {
        let b = self.src.as_bytes();
        let mut head = Code::default();
        head.s("function ").src(self.src, s.name).s("(");
        let mut scope = Vec::new();
        for (ps, pe) in js::split_top(b, s.params.start as usize, s.params.end as usize, b',') {
            let (ps, pe) = js::trim(b, ps, pe);
            if ps == pe {
                continue;
            }
            let mut ie = ps;
            while ie < pe && js::is_ident_char(b[ie]) {
                ie += 1;
            }
            if ie == ps || !js::is_ident_start(b[ps]) {
                return self.err(
                    "W0313",
                    "Snippet parameters must be plain names",
                    Span::new(ps, pe),
                    Some("Write `@snippet row(item)` and use `item.name` inside."),
                );
            }
            if !scope.is_empty() {
                head.s(", ");
            }
            head.mark(self.src, Span::new(ps, ie), Mark::Thunk);
            if ie < pe {
                head.src(self.src, Span::new(ie, pe));
            }
            scope.push((self.src[ps..ie].to_string(), Mark::Thunk));
        }
        head.s(") {\n");
        self.scopes.push(scope);
        let body = self.fragment(&s.body, ns, false, true);
        self.scopes.pop();
        out.append(head);
        match body {
            Some(c) => out.append(c),
            None => out.s(if self.ssr { "return '';\n" } else { "return null;\n" }),
        };
        out.s("}\n");
    }
}
