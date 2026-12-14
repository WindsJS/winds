/// Byte range into the `.winds` source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start: start as u32, end: end as u32 }
    }
    pub fn of<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start as usize..self.end as usize]
    }
    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// Stable code, e.g. `W0001`. See `spec/ERRORS.md`.
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub help: Option<String>,
    /// Edits that fix the problem, applied together. Empty when no fix is safe.
    pub fix: Vec<Edit>,
}

/// Text that replaces a span of the source; an empty span inserts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

impl Edit {
    pub fn new(span: Span, text: impl Into<String>) -> Self {
        Self { span, text: text.into() }
    }
}

#[derive(Debug, Default)]
pub struct Document {
    pub logic: Logic,
    pub nodes: Vec<Node>,
    pub style: Option<Style>,
    pub diagnostics: Vec<Diagnostic>,
}

/// The TypeScript part at the top of the file.
#[derive(Debug, Default)]
pub struct Logic {
    pub span: Span,
    /// Same length as `span`: keywords replaced by plain TS (`state` → `let  `, …).
    pub code: String,
    pub decls: Vec<Decl>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclKind {
    Prop { optional: bool, rest: bool },
    State,
    Derived,
    Effect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decl {
    pub kind: DeclKind,
    /// Span of the keyword itself.
    pub span: Span,
    /// Brace depth 0 (not inside a function or block).
    pub top_level: bool,
}

#[derive(Debug)]
pub struct Style {
    pub span: Span,
    pub content: Span,
}

#[derive(Debug)]
pub enum Node {
    Element(Element),
    Text(Text),
    Comment(Span),
    If(IfBlock),
    For(ForBlock),
    Switch(SwitchBlock),
    Await(AwaitBlock),
    Snippet(SnippetBlock),
    Render(RenderTag),
}

impl Node {
    pub fn span(&self) -> Span {
        match self {
            Node::Element(n) => n.span,
            Node::Text(n) => n.span,
            Node::Comment(span) => *span,
            Node::If(n) => n.span,
            Node::For(n) => n.span,
            Node::Switch(n) => n.span,
            Node::Await(n) => n.span,
            Node::Snippet(n) => n.span,
            Node::Render(n) => n.span,
        }
    }
}

#[derive(Debug)]
pub struct Element {
    pub span: Span,
    pub name: String,
    pub name_span: Span,
    pub attrs: Vec<Attr>,
    pub children: Vec<Node>,
    pub self_closing: bool,
}

#[derive(Debug)]
pub struct Attr {
    pub span: Span,
    pub kind: AttrKind,
}

#[derive(Debug)]
pub enum AttrKind {
    /// `name`, `name="text"`, `name={expr}`, `name="a {b} c"`.
    Named { name: String, name_span: Span, value: AttrValue },
    /// `{name}`: span of `name`.
    Shorthand(Span),
    /// `{...expr}`: span of `expr`.
    Spread(Span),
}

#[derive(Debug)]
pub enum AttrValue {
    None,
    /// Raw text between the quotes (entities not decoded).
    Text(Span),
    Expr(Span),
    Parts(Vec<Part>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Raw text (entities not decoded).
    Text(Span),
    /// Expression inside `{}`.
    Expr(Span),
}

#[derive(Debug)]
pub struct Text {
    pub span: Span,
    pub parts: Vec<Part>,
}

#[derive(Debug)]
pub struct IfBlock {
    pub span: Span,
    pub branches: Vec<Branch>,
}

#[derive(Debug)]
pub struct Branch {
    /// `None` for `@else`.
    pub test: Option<Span>,
    pub body: Vec<Node>,
}

#[derive(Debug)]
pub struct ForBlock {
    pub span: Span,
    pub item: Span,
    pub list: Span,
    pub key: Option<Span>,
    pub index: Option<Span>,
    pub body: Vec<Node>,
    pub empty: Option<Vec<Node>>,
}

#[derive(Debug)]
pub struct SwitchBlock {
    pub span: Span,
    pub subject: Span,
    pub cases: Vec<Case>,
}

#[derive(Debug)]
pub struct Case {
    pub span: Span,
    /// Empty for `@default`.
    pub tests: Vec<Span>,
    pub body: Vec<Node>,
}

#[derive(Debug)]
pub struct AwaitBlock {
    pub span: Span,
    pub promise: Span,
    pub pending: Vec<Node>,
    pub then: Option<(Option<Span>, Vec<Node>)>,
    pub catch: Option<(Option<Span>, Vec<Node>)>,
}

#[derive(Debug)]
pub struct SnippetBlock {
    pub span: Span,
    pub name: Span,
    /// Text between the parentheses.
    pub params: Span,
    pub body: Vec<Node>,
}

#[derive(Debug)]
pub struct RenderTag {
    pub span: Span,
    /// The call expression, e.g. `row(item)`.
    pub expr: Span,
}
