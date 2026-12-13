use std::collections::{HashMap, HashSet};

use crate::config::AgendaConfig;
use crate::grep::{LineCheck, TaskAddress, TaskLines};
use crate::index::task_wearing;
use crate::repository::MarkdownTaskRepository;
use crate::task::{
    Task, task_get_direct_children, tasks_attach_ancestors, tasks_resolve_trees, tasks_sort,
};
use serde::Serialize;

#[derive(Debug, PartialEq, Clone)]
enum Token {
    TagPrefix,
    PropertyPrefix,
    TitlePrefix,
    StatePrefix,
    FilePrefix,
    UidPrefix,
    ParentPrefix,
    And,
    Or,
    Lparen,
    Rparen,
    Minus,
    Equals,
    Ident(String),
    QuotedString(String),
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub enum FilterExpr {
    Tag(String),
    Property(String, Option<String>),
    Title(String),
    State(String),
    File(String),
    Uid(String),
    Parent(String),
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
    Not(Box<FilterExpr>),
}

#[derive(Debug, PartialEq)]
pub struct QueryError {
    pub message: String,
    pub pos: usize,
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "query error at position {}: {}", self.pos, self.message)
    }
}

const PREFIX_TAG: &str = "tag";
const PREFIX_PROPERTY: &str = "property";
const PREFIX_TITLE: &str = "title";
const PREFIX_STATE: &str = "state";
const PREFIX_FILE: &str = "file";
const PREFIX_UID: &str = "uid";
const PREFIX_PARENT: &str = "parent";

fn prefix_token(prefix: &str) -> Option<Token> {
    match prefix {
        PREFIX_TAG => Some(Token::TagPrefix),
        PREFIX_PROPERTY => Some(Token::PropertyPrefix),
        PREFIX_TITLE => Some(Token::TitlePrefix),
        PREFIX_STATE => Some(Token::StatePrefix),
        PREFIX_FILE => Some(Token::FilePrefix),
        PREFIX_UID => Some(Token::UidPrefix),
        PREFIX_PARENT => Some(Token::ParentPrefix),
        _ => None,
    }
}

/// A token and the character it starts at.
type Placed = (Token, usize);

/// `prefix:` or `prefix:value`, when `prefix` is a known one.
fn prefixed(word: &str, start: usize) -> Option<Vec<Placed>> {
    let (prefix, value) = word.split_once(':')?;
    let mut tokens = vec![(prefix_token(prefix)?, start)];
    if !value.is_empty() {
        let value_start = start + prefix.chars().count() + 1;
        tokens.push((Token::Ident(value.to_string()), value_start));
    }
    Some(tokens)
}

/// One run of word characters, starting at character `start`: `-prefix:value`,
/// `prefix:value`, `AND`, `OR`, or an identifier.
fn tokenize_word(word: &str, start: usize) -> Vec<Placed> {
    if let Some(rest) = word.strip_prefix('-')
        && let Some(mut tokens) = prefixed(rest, start + 1)
    {
        tokens.insert(0, (Token::Minus, start));
        return tokens;
    }
    let token = match word {
        "AND" => Token::And,
        "OR" => Token::Or,
        _ => match prefixed(word, start) {
            Some(tokens) => return tokens,
            None => Token::Ident(word.to_string()),
        },
    };
    vec![(token, start)]
}

fn tokenize(input: &str) -> Result<Vec<Placed>, QueryError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut pos = 0;

    while pos < chars.len() {
        let ch = chars[pos];

        if ch.is_whitespace() {
            pos += 1;
            continue;
        }

        match ch {
            '(' => {
                tokens.push((Token::Lparen, pos));
                pos += 1;
            }
            ')' => {
                tokens.push((Token::Rparen, pos));
                pos += 1;
            }
            '=' => {
                tokens.push((Token::Equals, pos));
                pos += 1;
            }
            '"' => {
                pos += 1;
                let start = pos;
                while pos < chars.len() && chars[pos] != '"' {
                    pos += 1;
                }
                if pos >= chars.len() {
                    return Err(QueryError {
                        message: "unterminated string".to_string(),
                        pos: start.saturating_sub(1),
                    });
                }
                let s: String = chars[start..pos].iter().collect();
                tokens.push((Token::QuotedString(s), start - 1));
                pos += 1;
            }
            _ if ch == '-' || ch.is_alphabetic() || ch == '_' || ch.is_ascii_digit() => {
                if ch == '-' && pos + 1 < chars.len() && chars[pos + 1] == '(' {
                    tokens.push((Token::Minus, pos));
                    pos += 1;
                    continue;
                }
                let start = pos;
                while pos < chars.len() {
                    let c = chars[pos];
                    if c == '"' {
                        break;
                    }
                    if c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/') {
                        pos += 1;
                    } else {
                        break;
                    }
                }
                let word: String = chars[start..pos].iter().collect();
                tokens.extend(tokenize_word(&word, start));
            }
            _ => {
                return Err(QueryError {
                    message: format!("unexpected character '{}'", ch),
                    pos,
                });
            }
        }
    }

    Ok(tokens)
}

struct ParserState<'a> {
    tokens: &'a [Placed],
    pos: usize,
    /// The input's length in characters: where "end of input" is.
    end: usize,
}

impl<'a> ParserState<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(token, _)| token)
    }

    /// The character the next token starts at, or the end of the input.
    fn at(&self) -> usize {
        self.tokens.get(self.pos).map_or(self.end, |(_, at)| *at)
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
    }

    fn expect_ident(&mut self, context: &str) -> Result<String, QueryError> {
        match self.peek().cloned() {
            Some(Token::Ident(s)) => {
                self.advance();
                Ok(s)
            }
            Some(Token::QuotedString(s)) => {
                self.advance();
                Ok(s)
            }
            Some(tok) => Err(QueryError {
                message: format!(
                    "expected value for {} but got {:?}",
                    context,
                    token_name(&tok)
                ),
                pos: self.at(),
            }),
            None => Err(QueryError {
                message: format!("expected value for {} but reached end of input", context),
                pos: self.at(),
            }),
        }
    }

    fn parse_expr(&mut self) -> Result<FilterExpr, QueryError> {
        let expr = self.parse_or()?;
        if let Some(token) = self.peek() {
            return Err(QueryError {
                message: format!("unexpected token {:?} after expression", token_name(token)),
                pos: self.at(),
            });
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<FilterExpr, QueryError> {
        let mut left = self.parse_and()?;
        while self.peek() == Some(&Token::Or) {
            self.advance();
            let right = self.parse_and()?;
            left = FilterExpr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<FilterExpr, QueryError> {
        let mut left = self.parse_not()?;
        while self.peek() == Some(&Token::And) {
            self.advance();
            let right = self.parse_not()?;
            left = FilterExpr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<FilterExpr, QueryError> {
        if self.peek() == Some(&Token::Minus) {
            self.advance();
            let expr = self.parse_atom()?;
            Ok(FilterExpr::Not(Box::new(expr)))
        } else {
            self.parse_atom()
        }
    }

    fn parse_atom(&mut self) -> Result<FilterExpr, QueryError> {
        match self.peek().cloned() {
            Some(Token::Lparen) => {
                self.advance();
                let expr = self.parse_or()?;
                match self.peek() {
                    Some(Token::Rparen) => {
                        self.advance();
                        Ok(expr)
                    }
                    Some(tok) => Err(QueryError {
                        message: format!("expected ')' but got {:?}", token_name(tok)),
                        pos: self.at(),
                    }),
                    None => Err(QueryError {
                        message: "expected ')' but reached end of input".to_string(),
                        pos: self.at(),
                    }),
                }
            }
            Some(Token::TagPrefix) => {
                self.advance();
                let value = self.expect_ident("tag")?;
                Ok(FilterExpr::Tag(value))
            }
            Some(Token::PropertyPrefix) => {
                self.advance();
                let key = self.expect_ident("property key")?;
                if self.peek() == Some(&Token::Equals) {
                    self.advance();
                    let value = self.expect_ident("property value")?;
                    Ok(FilterExpr::Property(key, Some(value)))
                } else {
                    Ok(FilterExpr::Property(key, None))
                }
            }
            Some(Token::TitlePrefix) => {
                self.advance();
                let query = self.expect_ident("title query")?;
                Ok(FilterExpr::Title(query))
            }
            Some(Token::StatePrefix) => {
                self.advance();
                let state = self.expect_ident("state")?;
                Ok(FilterExpr::State(state))
            }
            Some(Token::FilePrefix) => {
                self.advance();
                let path = self.expect_ident("file path")?;
                Ok(FilterExpr::File(path))
            }
            Some(Token::UidPrefix) => {
                self.advance();
                let uid = self.expect_ident("uid")?;
                Ok(FilterExpr::Uid(uid))
            }
            Some(Token::ParentPrefix) => {
                self.advance();
                let uid = self.expect_ident("parent id")?;
                Ok(FilterExpr::Parent(uid))
            }
            Some(tok) => Err(QueryError {
                message: format!("unexpected token {:?}", token_name(&tok)),
                pos: self.at(),
            }),
            None => Err(QueryError {
                message: "unexpected end of input".to_string(),
                pos: self.at(),
            }),
        }
    }
}

fn token_name(tok: &Token) -> &'static str {
    match tok {
        Token::TagPrefix => "tag:",
        Token::PropertyPrefix => "property:",
        Token::TitlePrefix => "title:",
        Token::StatePrefix => "state:",
        Token::FilePrefix => "file:",
        Token::UidPrefix => "uid:",
        Token::ParentPrefix => "parent:",
        Token::And => "AND",
        Token::Or => "OR",
        Token::Lparen => "(",
        Token::Rparen => ")",
        Token::Minus => "-",
        Token::Equals => "=",
        Token::Ident(_) => "ident",
        Token::QuotedString(_) => "quoted string",
    }
}

pub fn parse_query(input: &str) -> Result<FilterExpr, QueryError> {
    if input.trim().is_empty() {
        return Err(QueryError {
            message: "empty query".to_string(),
            pos: 0,
        });
    }
    let tokens = tokenize(input)?;
    let mut parser = ParserState {
        tokens: &tokens,
        pos: 0,
        end: input.chars().count(),
    };
    parser.parse_expr()
}

/// What a query needs from the vault beyond the task in hand: `parent:` asks
/// where a task sits, which its own line cannot answer. Resolved once per query,
/// before any task is evaluated, so `evaluate` stays a pure check of one task.
#[derive(Debug, Default)]
pub struct QueryContext {
    children: HashMap<String, HashSet<String>>,
}

impl QueryContext {
    pub fn resolve(config: &AgendaConfig, expr: &FilterExpr) -> Self {
        let mut context = QueryContext::default();
        context.collect(config, expr);
        context
    }

    fn collect(&mut self, config: &AgendaConfig, expr: &FilterExpr) {
        match expr {
            FilterExpr::Parent(uid) => {
                if self.children.contains_key(uid) {
                    return;
                }
                let addresses = task_wearing(config, uid)
                    .map(|address| task_get_direct_children(config, &address))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|child| child.id)
                    .collect();
                self.children.insert(uid.clone(), addresses);
            }
            FilterExpr::And(left, right) | FilterExpr::Or(left, right) => {
                self.collect(config, left);
                self.collect(config, right);
            }
            FilterExpr::Not(inner) => self.collect(config, inner),
            _ => {}
        }
    }

    /// The files holding the children of `uid`, once the context has resolved it.
    fn children_files(&self, uid: &str) -> Option<Vec<String>> {
        let ids = self.children.get(uid)?;
        let mut files: Vec<String> = ids
            .iter()
            .map(|id| TaskAddress::file_of(id).to_string())
            .collect();
        files.sort();
        files.dedup();
        Some(files)
    }

    fn is_child_of(&self, uid: &str, task: &Task) -> bool {
        self.children
            .get(uid)
            .is_some_and(|addresses| addresses.contains(&task.id))
    }
}

/// A tree is built with every node's body; without `--include-body` none is answered.
fn without_bodies(tasks: &mut [Task]) {
    for task in tasks {
        task.body.clear();
        without_bodies(&mut task.children);
    }
}

#[cfg(test)]
/// Evaluates with no vault behind it: a `parent:` term matches nothing.
pub fn evaluate(expr: &FilterExpr, task: &Task) -> bool {
    evaluate_in(expr, task, &QueryContext::default())
}

pub fn evaluate_in(expr: &FilterExpr, task: &Task, context: &QueryContext) -> bool {
    match expr {
        FilterExpr::Tag(value) => task.tags.contains(value),
        FilterExpr::Property(key, Some(value)) => task
            .properties
            .get(key)
            .is_some_and(|stored| PropertyValue::matches(stored, value)),
        FilterExpr::Property(key, None) => task.properties.contains_key(key),
        FilterExpr::Title(query) => task.title.to_lowercase().contains(&query.to_lowercase()),
        FilterExpr::State(state) => task.state == *state,
        FilterExpr::File(path) => TaskAddress::file_of(&task.id) == path,
        FilterExpr::Uid(uid) => task.uid.as_deref() == Some(uid.as_str()),
        FilterExpr::Parent(uid) => context.is_child_of(uid, task),
        FilterExpr::And(left, right) => {
            evaluate_in(left, task, context) && evaluate_in(right, task, context)
        }
        FilterExpr::Or(left, right) => {
            evaluate_in(left, task, context) || evaluate_in(right, task, context)
        }
        FilterExpr::Not(inner) => !evaluate_in(inner, task, context),
    }
}

#[cfg(test)]
pub fn filter_tasks(expr: &FilterExpr, tasks: &[Task]) -> Vec<Task> {
    filter_tasks_in(expr, tasks, &QueryContext::default())
}

#[cfg(test)]
pub fn filter_tasks_in(expr: &FilterExpr, tasks: &[Task], context: &QueryContext) -> Vec<Task> {
    tasks
        .iter()
        .filter(|t| evaluate_in(expr, t, context))
        .cloned()
        .collect()
}

#[cfg(test)]
pub fn parse_and_filter(query: &str, tasks: &[Task]) -> Result<Vec<Task>, QueryError> {
    let expr = parse_query(query)?;
    Ok(filter_tasks(&expr, tasks))
}

/// What `Query::tasks` adds around the matches.
#[derive(Debug, Default, Clone)]
pub struct Include {
    /// Each match comes with its subtree.
    pub children: bool,
    /// Each match comes under the ancestors above it.
    pub ancestors: bool,
    /// Each task carries its body text.
    pub body: bool,
    /// Sort criteria; empty means the config's.
    pub sort: Vec<String>,
}

/// A query ready to run: parsed, analysed, its context to be resolved against the vault.
///
/// The one owner of `get`'s pipeline — strategy (pattern and line check made together), read,
/// `parent:` context, filter, sort, trees, ancestors — so no caller wires the phases by hand.
pub struct Query<'a> {
    config: &'a AgendaConfig,
    expr: Option<FilterExpr>,
}

impl<'a> Query<'a> {
    pub fn prepare(config: &'a AgendaConfig, text: &str) -> Result<Self, QueryError> {
        let expr = parse_query(text)?;
        Ok(Query {
            config,
            expr: Some(expr),
        })
    }

    /// No filter: every task.
    pub fn everything(config: &'a AgendaConfig) -> Self {
        Query { config, expr: None }
    }

    /// The tasks the query matches, read from the vault.
    pub fn tasks(&self, include: &Include) -> Result<Vec<Task>, String> {
        let repo = MarkdownTaskRepository::new(self.config);
        let (context, strategy) = match &self.expr {
            Some(expr) => {
                let context = QueryContext::resolve(self.config, expr);
                let strategy = analyze_in(expr, &context);
                (context, strategy)
            }
            None => (QueryContext::default(), GrepStrategy::All),
        };
        let tasks = repo.load_tasks_for_query(&strategy, include.body)?;

        let mut tasks = self.filter_in(tasks, &context);
        tasks_sort(self.config, &mut tasks, &include.sort);
        if include.children {
            tasks = tasks_resolve_trees(self.config, tasks);
        }
        if include.ancestors {
            tasks = tasks_attach_ancestors(self.config, tasks);
        }
        if !include.body {
            without_bodies(&mut tasks);
        }
        Ok(tasks)
    }

    /// How the query is read, context-free (`parent:` reads every file): the syntax tree,
    /// the grep strategy and its regex.
    pub fn explain(&self) -> serde_json::Value {
        let Some(expr) = &self.expr else {
            return serde_json::json!({ "ast": null, "strategy": GrepStrategy::All,
                "regex": strategy_regex(&GrepStrategy::All, &self.config.states) });
        };
        let strategy = analyze_query(expr);
        serde_json::json!({
            "ast": expr,
            "regex": strategy_regex(&strategy, &self.config.states),
            "strategy": strategy,
        })
    }

    /// The tasks of `tasks` the query matches, for a caller that already holds a set.
    pub fn filter(&self, tasks: Vec<Task>) -> Vec<Task> {
        let Some(expr) = &self.expr else {
            return tasks;
        };
        let context = QueryContext::resolve(self.config, expr);
        self.filter_in(tasks, &context)
    }

    fn filter_in(&self, tasks: Vec<Task>, context: &QueryContext) -> Vec<Task> {
        let Some(expr) = &self.expr else {
            return tasks;
        };
        tasks
            .into_iter()
            .filter(|task| evaluate_in(expr, task, context))
            .collect()
    }
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub enum GrepStrategy {
    All,
    Tag {
        tag: String,
    },
    MultiTag {
        tags: Vec<String>,
    },
    IncludeState {
        states: HashSet<String>,
    },
    ExcludeState {
        exclude: HashSet<String>,
    },
    Property {
        property: String,
    },
    Union {
        strategies: Vec<GrepStrategy>,
    },
    /// Only these files are read (sorted); every task line in them.
    Files {
        files: Vec<String>,
    },
}

/// Chooses which lines are read off disk before `evaluate` applies the full
/// expression to them. The strategy must therefore match a *superset* of the
/// tasks the expression can accept: a task its grep never reads can never be
/// returned, no matter what `evaluate` would have said about it.
pub fn analyze_query(expr: &FilterExpr) -> GrepStrategy {
    analyze_in(expr, &QueryContext::default())
}

/// `analyze_query` with the `parent:` terms resolved: a parent's children share its file.
fn analyze_in(expr: &FilterExpr, context: &QueryContext) -> GrepStrategy {
    match expr {
        FilterExpr::Tag(tag) => GrepStrategy::Tag { tag: tag.clone() },
        FilterExpr::State(state) => GrepStrategy::IncludeState {
            states: state_set(state),
        },
        FilterExpr::Property(key, value) => GrepStrategy::Property {
            property: property_filter(key, value),
        },
        FilterExpr::Title(_) => GrepStrategy::All,
        FilterExpr::File(path) => GrepStrategy::Files {
            files: vec![path.clone()],
        },
        FilterExpr::Parent(uid) => match context.children_files(uid) {
            Some(files) => GrepStrategy::Files { files },
            None => GrepStrategy::All,
        },
        FilterExpr::Uid(uid) => GrepStrategy::Property {
            property: format!("id={}", uid),
        },
        FilterExpr::Not(inner) => match inner.as_ref() {
            FilterExpr::State(state) => GrepStrategy::ExcludeState {
                exclude: state_set(state),
            },
            _ => GrepStrategy::All,
        },
        FilterExpr::And(left, right) => {
            strategy_intersect(analyze_in(left, context), analyze_in(right, context))
        }
        FilterExpr::Or(left, right) => {
            strategy_union(analyze_in(left, context), analyze_in(right, context))
        }
    }
}

fn state_set(state: &str) -> HashSet<String> {
    let mut states = HashSet::new();
    states.insert(state.to_string());
    states
}

fn property_filter(key: &str, value: &Option<String>) -> String {
    match value {
        Some(v) => format!("{}={}", key, v),
        None => key.to_string(),
    }
}

/// A task satisfying `left AND right` satisfies both sides, so grepping for
/// either side alone is still guaranteed to read it — keep the narrower one.
fn strategy_intersect(left: GrepStrategy, right: GrepStrategy) -> GrepStrategy {
    match (left, right) {
        (
            GrepStrategy::ExcludeState { exclude: left },
            GrepStrategy::ExcludeState { exclude: right },
        ) => GrepStrategy::ExcludeState {
            exclude: left.union(&right).cloned().collect(),
        },
        (GrepStrategy::Files { files: left }, GrepStrategy::Files { files: right }) => {
            GrepStrategy::Files {
                files: left.into_iter().filter(|f| right.contains(f)).collect(),
            }
        }
        (left, right) => {
            if strategy_priority(&left) >= strategy_priority(&right) {
                left
            } else {
                right
            }
        }
    }
}

/// A task satisfying `left OR right` may satisfy only one of the two sides, so
/// the grep has to cover both. Narrowing to a single side here is what silently
/// hides tasks the query should have matched.
fn strategy_union(left: GrepStrategy, right: GrepStrategy) -> GrepStrategy {
    match (left, right) {
        (GrepStrategy::All, _) | (_, GrepStrategy::All) => GrepStrategy::All,
        (GrepStrategy::Files { files: left }, GrepStrategy::Files { files: right }) => {
            let mut files = [left, right].concat();
            files.sort();
            files.dedup();
            GrepStrategy::Files { files }
        }
        // A file set cannot sit beside another alternative: the others read every file.
        (GrepStrategy::Files { .. }, _) | (_, GrepStrategy::Files { .. }) => GrepStrategy::All,
        (
            GrepStrategy::IncludeState { states: left },
            GrepStrategy::IncludeState { states: right },
        ) => GrepStrategy::IncludeState {
            states: left.union(&right).cloned().collect(),
        },
        (
            GrepStrategy::ExcludeState { exclude: left },
            GrepStrategy::ExcludeState { exclude: right },
        ) => GrepStrategy::ExcludeState {
            exclude: left.intersection(&right).cloned().collect(),
        },
        (left, right) => match (strategy_tags(&left), strategy_tags(&right)) {
            (Some(left_tags), Some(right_tags)) => GrepStrategy::MultiTag {
                tags: [left_tags, right_tags].concat(),
            },
            _ => GrepStrategy::Union {
                strategies: [strategy_alternatives(left), strategy_alternatives(right)].concat(),
            },
        },
    }
}

fn strategy_tags(strategy: &GrepStrategy) -> Option<Vec<String>> {
    match strategy {
        GrepStrategy::Tag { tag } => Some(vec![tag.clone()]),
        GrepStrategy::MultiTag { tags } => Some(tags.clone()),
        _ => None,
    }
}

fn strategy_alternatives(strategy: GrepStrategy) -> Vec<GrepStrategy> {
    match strategy {
        GrepStrategy::Union { strategies } => strategies,
        other => vec![other],
    }
}

fn strategy_priority(s: &GrepStrategy) -> u8 {
    match s {
        GrepStrategy::All => 0,
        GrepStrategy::Files { .. } => 6,
        GrepStrategy::ExcludeState { .. } => 1,
        GrepStrategy::IncludeState { .. } => 2,
        GrepStrategy::Property { .. } => 3,
        GrepStrategy::Tag { .. } => 4,
        GrepStrategy::MultiTag { .. } => 5,
        GrepStrategy::Union { strategies } => {
            strategies.iter().map(strategy_priority).min().unwrap_or(0)
        }
    }
}

/// Matches `#name` for any of `names`, written as a tag: after whitespace or at the start of a
/// line, before whitespace, closing punctuation or the end (`task::tag_ranges`).
fn tags_pattern<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.map(|name| regex::escape(name)).collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        r"(?m:^|[^\S\n])#(?:{})(?m:$|[^\S\n]|[.,;:!?)\]])",
        names.join("|")
    )
}

/// Matches a bullet whose first word is one of `states`: `* TODO title` (`line::lead_word`).
fn states_pattern<'a>(states: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = states.map(|name| regex::escape(name)).collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        r"(?m:^)[^\S\n]*[-*+][^\S\n]+(?:{})(?m:$|[^\S\n])",
        names.join("|")
    )
}

fn pattern_get(states: &[String], excluded: Option<&HashSet<String>>) -> String {
    states_pattern(
        states
            .iter()
            .filter(|state| excluded.is_none_or(|ex| !ex.contains(*state))),
    )
}

fn pattern_get_include(states: &[String], included: &HashSet<String>) -> String {
    states_pattern(states.iter().filter(|state| included.contains(*state)))
}

/// Pattern matching any of the given tags; whether the line is a task is the line check's.
fn pattern_get_tags(tags: &[String]) -> String {
    tags_pattern(tags.iter())
}

/// "A date matches a datetime", written once: asking for a date also accepts that date with a
/// time (`@due(2026-07-06T10:00)`), asking for a datetime accepts only itself. `matches` is the
/// check on a stored value; `pattern` is the same rule as the prefilter regex.
struct PropertyValue;

impl PropertyValue {
    fn matches(stored: &str, wanted: &str) -> bool {
        if wanted.contains('T') {
            stored == wanted
        } else {
            stored.split('T').next().unwrap_or(stored) == wanted
        }
    }

    /// `property` is a bare key (any value) or `key=value`.
    fn pattern(property: &str) -> String {
        match property.split_once('=') {
            Some((key, value)) => format!(
                r"@{}\({}(?:T[^)]*)?\)",
                regex::escape(key),
                regex::escape(value)
            ),
            None => format!("@{}\\([^)]+\\)", regex::escape(property)),
        }
    }
}

/// What a strategy's matches must satisfy beyond its pattern: the other half of the answer
/// `GrepStrategy::lines` makes, so the two are never picked apart.
fn line_check_for(strategy: &GrepStrategy) -> LineCheck {
    match strategy {
        // The pattern is state words after a marker, so every match is a task line.
        GrepStrategy::All
        | GrepStrategy::Files { .. }
        | GrepStrategy::IncludeState { .. }
        | GrepStrategy::ExcludeState { .. } => LineCheck::PatternOnly,
        GrepStrategy::Tag { tag } => LineCheck::TaggedTaskLine {
            tags: vec![tag.clone()],
        },
        GrepStrategy::MultiTag { tags } => LineCheck::TaggedTaskLine { tags: tags.clone() },
        // A `@key(value)` annotation, or a union of patterns, can match a line
        // that carries no state at all.
        GrepStrategy::Property { .. } | GrepStrategy::Union { .. } => LineCheck::TaskLine,
    }
}

impl GrepStrategy {
    /// The prefilter and the line check this strategy reads the vault with.
    pub fn lines(&self, all_states: &[String]) -> TaskLines {
        TaskLines {
            pattern: strategy_regex(self, all_states),
            check: line_check_for(self),
            files: match self {
                GrepStrategy::Files { files } => Some(files.clone()),
                _ => None,
            },
        }
    }
}

pub fn strategy_regex(strategy: &GrepStrategy, all_states: &[String]) -> String {
    match strategy {
        GrepStrategy::All | GrepStrategy::Files { .. } => pattern_get(all_states, None),
        GrepStrategy::Tag { tag } => pattern_get_tags(std::slice::from_ref(tag)),
        GrepStrategy::MultiTag { tags } => pattern_get_tags(tags),
        GrepStrategy::IncludeState { states } => pattern_get_include(all_states, states),
        GrepStrategy::ExcludeState { exclude } => pattern_get(all_states, Some(exclude)),
        GrepStrategy::Property { property } => PropertyValue::pattern(property),
        GrepStrategy::Union { strategies } => strategies
            .iter()
            .map(|s| strategy_regex(s, all_states))
            .collect::<Vec<_>>()
            .join("|"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_parse_parent() {
        assert_eq!(
            super::parse_query("parent:12 OR tag:x").unwrap(),
            super::FilterExpr::Or(
                Box::new(super::FilterExpr::Parent("12".to_string())),
                Box::new(super::FilterExpr::Tag("x".to_string())),
            )
        );
    }

    #[test]
    fn an_error_names_the_character_it_is_at_not_the_token() {
        let at = |query: &str| super::parse_query(query).unwrap_err().pos;

        assert_eq!(at("state:TODO OR"), 13);
        assert_eq!(at("tag:x AND )"), 10);
        assert_eq!(at("(tag:x tag:y"), 7);
        assert_eq!(at("tag:ü AND -tag:"), 15);
        assert_eq!(at("tag:x $"), 6);
    }

    use super::*;
    use regex::Regex;
    use std::collections::HashSet;

    /// The tokens without where each starts.
    fn tokenize(input: &str) -> Result<Vec<Token>, QueryError> {
        super::tokenize(input).map(|placed| placed.into_iter().map(|(token, _)| token).collect())
    }

    use crate::task::Task;
    use indexmap::IndexMap;

    fn make_task(
        id: &str,
        title: &str,
        state: &str,
        tags: Vec<&str>,
        properties: Vec<(&str, &str)>,
    ) -> Task {
        Task {
            title: title.to_string(),
            state: state.to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            raw: String::new(),
            body: String::new(),
            id: id.to_string(),
            parent: None,
            children: vec![],
            properties: {
                let mut map = IndexMap::new();
                for (k, v) in properties {
                    map.insert(k.to_string(), v.to_string());
                }
                map
            },
            uid: None,
            _ancestor: false,
        }
    }

    #[test]
    fn test_tokenize_simple_tag() {
        let tokens = tokenize("tag:foo").unwrap();
        assert_eq!(
            tokens,
            vec![Token::TagPrefix, Token::Ident("foo".to_string())]
        );
    }

    #[test]
    fn test_tokenize_negated_tag() {
        let tokens = tokenize("-tag:foo").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Minus,
                Token::TagPrefix,
                Token::Ident("foo".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_tag_with_underscore() {
        let tokens = tokenize("tag:foo_bar").unwrap();
        assert_eq!(
            tokens,
            vec![Token::TagPrefix, Token::Ident("foo_bar".to_string())]
        );
    }

    #[test]
    fn test_tokenize_negated_tag_with_underscore() {
        let tokens = tokenize("-tag:foo_bar").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Minus,
                Token::TagPrefix,
                Token::Ident("foo_bar".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_property() {
        let tokens = tokenize("property:bar=baz").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::PropertyPrefix,
                Token::Ident("bar".to_string()),
                Token::Equals,
                Token::Ident("baz".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_property_exists() {
        let tokens = tokenize("property:bar").unwrap();
        assert_eq!(
            tokens,
            vec![Token::PropertyPrefix, Token::Ident("bar".to_string())]
        );
    }

    #[test]
    fn test_tokenize_title() {
        let tokens = tokenize("title:meeting").unwrap();
        assert_eq!(
            tokens,
            vec![Token::TitlePrefix, Token::Ident("meeting".to_string())]
        );
    }

    #[test]
    fn test_tokenize_title_quoted() {
        let tokens = tokenize(r#"title:"hello world""#).unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::TitlePrefix,
                Token::QuotedString("hello world".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_quoted_with_space() {
        let tokens = tokenize(r#"tag:"foo bar""#).unwrap();
        assert_eq!(
            tokens,
            vec![Token::TagPrefix, Token::QuotedString("foo bar".to_string())]
        );
    }

    #[test]
    fn test_tokenize_state() {
        let tokens = tokenize("state:TODO").unwrap();
        assert_eq!(
            tokens,
            vec![Token::StatePrefix, Token::Ident("TODO".to_string())]
        );
    }

    #[test]
    fn test_tokenize_and_or() {
        let tokens = tokenize("tag:foo AND tag:bar OR tag:baz").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::TagPrefix,
                Token::Ident("foo".to_string()),
                Token::And,
                Token::TagPrefix,
                Token::Ident("bar".to_string()),
                Token::Or,
                Token::TagPrefix,
                Token::Ident("baz".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_parentheses() {
        let tokens = tokenize("(tag:foo OR tag:bar) AND property:prio=high").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Lparen,
                Token::TagPrefix,
                Token::Ident("foo".to_string()),
                Token::Or,
                Token::TagPrefix,
                Token::Ident("bar".to_string()),
                Token::Rparen,
                Token::And,
                Token::PropertyPrefix,
                Token::Ident("prio".to_string()),
                Token::Equals,
                Token::Ident("high".to_string())
            ]
        );
    }

    #[test]
    fn test_tokenize_negated_group() {
        let tokens = tokenize("-(tag:foo AND tag:bar)").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Minus,
                Token::Lparen,
                Token::TagPrefix,
                Token::Ident("foo".to_string()),
                Token::And,
                Token::TagPrefix,
                Token::Ident("bar".to_string()),
                Token::Rparen
            ]
        );
    }

    #[test]
    fn test_tokenize_unterminated_string() {
        let result = tokenize(r#"tag:"foo"#);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_simple_tag() {
        let expr = parse_query("tag:foo").unwrap();
        assert_eq!(expr, FilterExpr::Tag("foo".to_string()));
    }

    #[test]
    fn test_parse_negated_tag() {
        let expr = parse_query("-tag:foo").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Not(Box::new(FilterExpr::Tag("foo".to_string())))
        );
    }

    #[test]
    fn test_parse_property() {
        let expr = parse_query("property:bar=baz").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Property("bar".to_string(), Some("baz".to_string()))
        );
    }

    #[test]
    fn test_parse_property_exists() {
        let expr = parse_query("property:bar").unwrap();
        assert_eq!(expr, FilterExpr::Property("bar".to_string(), None));
    }

    #[test]
    fn test_parse_title() {
        let expr = parse_query("title:meeting").unwrap();
        assert_eq!(expr, FilterExpr::Title("meeting".to_string()));
    }

    #[test]
    fn test_parse_state() {
        let expr = parse_query("state:TODO").unwrap();
        assert_eq!(expr, FilterExpr::State("TODO".to_string()));
    }

    #[test]
    fn test_parse_and() {
        let expr = parse_query("tag:foo AND tag:bar").unwrap();
        assert_eq!(
            expr,
            FilterExpr::And(
                Box::new(FilterExpr::Tag("foo".to_string())),
                Box::new(FilterExpr::Tag("bar".to_string()))
            )
        );
    }

    #[test]
    fn test_parse_or() {
        let expr = parse_query("tag:foo OR tag:bar").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Or(
                Box::new(FilterExpr::Tag("foo".to_string())),
                Box::new(FilterExpr::Tag("bar".to_string()))
            )
        );
    }

    #[test]
    fn test_parse_nested() {
        let expr = parse_query("(tag:foo OR tag:bar) AND property:prio=high").unwrap();
        assert_eq!(
            expr,
            FilterExpr::And(
                Box::new(FilterExpr::Or(
                    Box::new(FilterExpr::Tag("foo".to_string())),
                    Box::new(FilterExpr::Tag("bar".to_string()))
                )),
                Box::new(FilterExpr::Property(
                    "prio".to_string(),
                    Some("high".to_string())
                ))
            )
        );
    }

    #[test]
    fn test_parse_and_precedence_over_or() {
        let expr = parse_query("tag:a AND tag:b OR tag:c").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Or(
                Box::new(FilterExpr::And(
                    Box::new(FilterExpr::Tag("a".to_string())),
                    Box::new(FilterExpr::Tag("b".to_string()))
                )),
                Box::new(FilterExpr::Tag("c".to_string()))
            )
        );
    }

    #[test]
    fn test_parse_negated_group() {
        let expr = parse_query("-(tag:foo AND tag:bar)").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Not(Box::new(FilterExpr::And(
                Box::new(FilterExpr::Tag("foo".to_string())),
                Box::new(FilterExpr::Tag("bar".to_string()))
            )))
        );
    }

    #[test]
    fn test_parse_negated_title() {
        let expr = parse_query("-title:meeting").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Not(Box::new(FilterExpr::Title("meeting".to_string())))
        );
    }

    #[test]
    fn test_parse_negated_state() {
        let expr = parse_query("-state:DONE").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Not(Box::new(FilterExpr::State("DONE".to_string())))
        );
    }

    #[test]
    fn test_parse_three_way_and() {
        let expr = parse_query("tag:foo AND property:bar=baz AND -tag:foo_bar").unwrap();
        assert_eq!(
            expr,
            FilterExpr::And(
                Box::new(FilterExpr::And(
                    Box::new(FilterExpr::Tag("foo".to_string())),
                    Box::new(FilterExpr::Property(
                        "bar".to_string(),
                        Some("baz".to_string())
                    ))
                )),
                Box::new(FilterExpr::Not(Box::new(FilterExpr::Tag(
                    "foo_bar".to_string()
                ))))
            )
        );
    }

    #[test]
    fn test_parse_empty() {
        let result = parse_query("");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_empty_whitespace() {
        let result = parse_query("   ");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_invalid_prefix() {
        let result = parse_query("foo:bar");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_missing_rparen() {
        let result = parse_query("(tag:foo");
        assert!(result.is_err());
    }

    #[test]
    fn test_evaluate_tag() {
        let task = make_task("t:1", "task one", "TODO", vec!["foo", "bar"], vec![]);
        assert!(evaluate(&FilterExpr::Tag("foo".to_string()), &task));
        assert!(evaluate(&FilterExpr::Tag("bar".to_string()), &task));
        assert!(!evaluate(&FilterExpr::Tag("baz".to_string()), &task));
    }

    #[test]
    fn test_evaluate_not_tag() {
        let task = make_task("t:1", "task one", "TODO", vec!["foo"], vec![]);
        let expr = FilterExpr::Not(Box::new(FilterExpr::Tag("foo".to_string())));
        assert!(!evaluate(&expr, &task));

        let expr2 = FilterExpr::Not(Box::new(FilterExpr::Tag("baz".to_string())));
        assert!(evaluate(&expr2, &task));
    }

    #[test]
    fn test_evaluate_property() {
        let task = make_task("t:1", "task", "TODO", vec![], vec![("priority", "high")]);
        assert!(evaluate(
            &FilterExpr::Property("priority".to_string(), Some("high".to_string())),
            &task
        ));
        assert!(!evaluate(
            &FilterExpr::Property("priority".to_string(), Some("low".to_string())),
            &task
        ));
        assert!(evaluate(
            &FilterExpr::Property("priority".to_string(), None),
            &task
        ));
        assert!(!evaluate(
            &FilterExpr::Property("scheduled".to_string(), None),
            &task
        ));
    }

    #[test]
    fn test_evaluate_property_date_strips_time() {
        let task = make_task(
            "t:1",
            "task",
            "TODO",
            vec![],
            vec![("scheduled", "2024-01-15T10:00")],
        );
        assert!(evaluate(
            &FilterExpr::Property("scheduled".to_string(), Some("2024-01-15".to_string())),
            &task
        ));
    }

    #[test]
    fn test_evaluate_title() {
        let task = make_task("t:1", "buy milk", "TODO", vec![], vec![]);
        assert!(evaluate(&FilterExpr::Title("milk".to_string()), &task));
        assert!(evaluate(&FilterExpr::Title("MILK".to_string()), &task));
        assert!(!evaluate(&FilterExpr::Title("eggs".to_string()), &task));
    }

    #[test]
    fn test_evaluate_state() {
        let task = make_task("t:1", "task", "TODO", vec![], vec![]);
        assert!(evaluate(&FilterExpr::State("TODO".to_string()), &task));
        assert!(!evaluate(&FilterExpr::State("DONE".to_string()), &task));
    }

    #[test]
    fn test_evaluate_and() {
        let task = make_task(
            "t:1",
            "task",
            "TODO",
            vec!["foo", "bar"],
            vec![("prio", "high")],
        );
        let expr = FilterExpr::And(
            Box::new(FilterExpr::Tag("foo".to_string())),
            Box::new(FilterExpr::Tag("bar".to_string())),
        );
        assert!(evaluate(&expr, &task));

        let expr2 = FilterExpr::And(
            Box::new(FilterExpr::Tag("foo".to_string())),
            Box::new(FilterExpr::Tag("baz".to_string())),
        );
        assert!(!evaluate(&expr2, &task));
    }

    #[test]
    fn test_evaluate_or() {
        let task = make_task("t:1", "task", "TODO", vec!["foo"], vec![]);
        let expr = FilterExpr::Or(
            Box::new(FilterExpr::Tag("foo".to_string())),
            Box::new(FilterExpr::Tag("bar".to_string())),
        );
        assert!(evaluate(&expr, &task));

        let expr2 = FilterExpr::Or(
            Box::new(FilterExpr::Tag("baz".to_string())),
            Box::new(FilterExpr::Tag("qux".to_string())),
        );
        assert!(!evaluate(&expr2, &task));
    }

    #[test]
    fn test_evaluate_not() {
        let task = make_task("t:1", "task", "TODO", vec!["foo"], vec![]);
        let expr = FilterExpr::Not(Box::new(FilterExpr::Tag("foo".to_string())));
        assert!(!evaluate(&expr, &task));

        let expr2 = FilterExpr::Not(Box::new(FilterExpr::Tag("bar".to_string())));
        assert!(evaluate(&expr2, &task));
    }

    #[test]
    fn test_filter_tasks_empty_list() {
        let expr = parse_query("tag:foo").unwrap();
        let tasks: Vec<Task> = vec![];
        let result = filter_tasks(&expr, &tasks);
        assert!(result.is_empty());
    }

    #[test]
    fn test_filter_tasks_multiple() {
        let t1 = make_task("t:1", "one", "TODO", vec!["foo"], vec![]);
        let t2 = make_task("t:2", "two", "DONE", vec!["bar"], vec![]);
        let t3 = make_task("t:3", "three", "IN_PROGRESS", vec!["foo", "bar"], vec![]);

        let tasks = vec![t1.clone(), t2.clone(), t3.clone()];

        let expr = parse_query("tag:foo").unwrap();
        let result = filter_tasks(&expr, &tasks);
        assert_eq!(result.len(), 2);
        assert!(result.contains(&t1));
        assert!(result.contains(&t3));
        assert!(!result.contains(&t2));
    }

    #[test]
    fn test_parse_and_filter() {
        let t1 = make_task("t:1", "one", "TODO", vec!["foo"], vec![("bar", "baz")]);
        let t2 = make_task(
            "t:2",
            "two",
            "TODO",
            vec!["foo", "foo_bar"],
            vec![("bar", "baz")],
        );
        let t3 = make_task("t:3", "three", "TODO", vec!["foo"], vec![("bar", "other")]);

        let tasks = vec![t1.clone(), t2.clone(), t3.clone()];

        let result =
            parse_and_filter("tag:foo AND property:bar=baz AND -tag:foo_bar", &tasks).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result.contains(&t1));
    }

    #[test]
    fn test_parse_and_filter_quoted_title() {
        let t1 = make_task("t:1", "buy milk", "TODO", vec![], vec![]);
        let t2 = make_task("t:2", "buy eggs", "TODO", vec![], vec![]);

        let tasks = vec![t1.clone(), t2.clone()];

        let result = parse_and_filter(r#"title:"buy milk""#, &tasks).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result.contains(&t1));
    }

    #[test]
    fn test_parse_and_filter_nested() {
        let t1 = make_task("t:1", "one", "TODO", vec!["bug"], vec![]);
        let t2 = make_task(
            "t:2",
            "two",
            "TODO",
            vec!["feature"],
            vec![("prio", "high")],
        );
        let t3 = make_task("t:3", "three", "TODO", vec!["bug"], vec![("prio", "high")]);
        let t4 = make_task("t:4", "four", "TODO", vec!["feature"], vec![]);

        let tasks = vec![t1.clone(), t2.clone(), t3.clone(), t4.clone()];

        let result =
            parse_and_filter("(tag:bug OR tag:feature) AND property:prio=high", &tasks).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result.contains(&t2));
        assert!(result.contains(&t3));
    }

    #[test]
    fn test_analyze_simple_tag() {
        let expr = parse_query("tag:foo").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::Tag {
                tag: "foo".to_string()
            }
        );
    }

    #[test]
    fn test_analyze_simple_state() {
        let expr = parse_query("state:TODO").unwrap();
        let strategy = analyze_query(&expr);
        let mut expected = HashSet::new();
        expected.insert("TODO".to_string());
        assert_eq!(strategy, GrepStrategy::IncludeState { states: expected });
    }

    #[test]
    fn test_analyze_negated_state() {
        let expr = parse_query("-state:DONE").unwrap();
        let strategy = analyze_query(&expr);
        let mut expected = HashSet::new();
        expected.insert("DONE".to_string());
        assert_eq!(strategy, GrepStrategy::ExcludeState { exclude: expected });
    }

    #[test]
    fn test_analyze_simple_property() {
        let expr = parse_query("property:prio").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::Property {
                property: "prio".to_string()
            }
        );
    }

    #[test]
    fn test_analyze_property_with_value() {
        let expr = parse_query("property:prio=high").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::Property {
                property: "prio=high".to_string()
            }
        );
    }

    #[test]
    fn test_analyze_or_tags() {
        let expr = parse_query("tag:foo OR tag:bar").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::MultiTag {
                tags: vec!["foo".to_string(), "bar".to_string()]
            }
        );
    }

    #[test]
    fn test_analyze_or_states() {
        let expr = parse_query("state:TODO OR state:DONE").unwrap();
        let strategy = analyze_query(&expr);
        let mut expected = HashSet::new();
        expected.insert("TODO".to_string());
        expected.insert("DONE".to_string());
        assert_eq!(strategy, GrepStrategy::IncludeState { states: expected });
    }

    #[test]
    fn test_analyze_and_picks_tag_over_property() {
        let expr = parse_query("tag:foo AND property:prio=high").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::Tag {
                tag: "foo".to_string()
            }
        );
    }

    #[test]
    fn test_analyze_title_returns_all() {
        let expr = parse_query("title:meeting").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(strategy, GrepStrategy::All);
    }

    #[test]
    fn test_analyze_negated_tag_returns_all() {
        let expr = parse_query("-tag:foo").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(strategy, GrepStrategy::All);
    }

    #[test]
    fn test_analyze_mixed_or_covers_both_branches() {
        let expr = parse_query("tag:foo OR state:TODO").unwrap();
        let strategy = analyze_query(&expr);
        let mut states = HashSet::new();
        states.insert("TODO".to_string());
        assert_eq!(
            strategy,
            GrepStrategy::Union {
                strategies: vec![
                    GrepStrategy::Tag {
                        tag: "foo".to_string()
                    },
                    GrepStrategy::IncludeState { states },
                ]
            }
        );
    }

    #[test]
    fn test_analyze_or_properties_keeps_every_branch() {
        let expr = parse_query(
            "property:scheduled=2026-07-06 OR property:scheduled=2026-07-07 OR property:scheduled=2026-07-08",
        )
        .unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::Union {
                strategies: vec![
                    GrepStrategy::Property {
                        property: "scheduled=2026-07-06".to_string()
                    },
                    GrepStrategy::Property {
                        property: "scheduled=2026-07-07".to_string()
                    },
                    GrepStrategy::Property {
                        property: "scheduled=2026-07-08".to_string()
                    },
                ]
            }
        );
    }

    #[test]
    fn test_analyze_and_merges_excluded_states() {
        let expr = parse_query("-state:DONE AND -state:ARCHIVED").unwrap();
        let strategy = analyze_query(&expr);
        let mut expected = HashSet::new();
        expected.insert("DONE".to_string());
        expected.insert("ARCHIVED".to_string());
        assert_eq!(strategy, GrepStrategy::ExcludeState { exclude: expected });
    }

    #[test]
    fn test_analyze_week_view_query_greps_open_tasks_and_every_day() {
        let expr = parse_query(
            "(-state:DONE AND -state:ARCHIVED) OR (property:scheduled=2026-07-06 OR property:scheduled=2026-07-07)",
        )
        .unwrap();
        let strategy = analyze_query(&expr);

        let mut exclude = HashSet::new();
        exclude.insert("DONE".to_string());
        exclude.insert("ARCHIVED".to_string());
        assert_eq!(
            strategy,
            GrepStrategy::Union {
                strategies: vec![
                    GrepStrategy::ExcludeState { exclude },
                    GrepStrategy::Property {
                        property: "scheduled=2026-07-06".to_string()
                    },
                    GrepStrategy::Property {
                        property: "scheduled=2026-07-07".to_string()
                    },
                ]
            }
        );

        let states: Vec<String> = crate::grep::TASK_STATES
            .iter()
            .map(|s| s.to_string())
            .collect();
        let regex = strategy_regex(&strategy, &states);
        assert!(
            Regex::new(&regex).unwrap().is_match("- TODO a"),
            "union regex must grep open states"
        );
        for day in ["2026-07-06", "2026-07-07"] {
            let day_regex = strategy_regex(
                &GrepStrategy::Property {
                    property: format!("scheduled={}", day),
                },
                &states,
            );
            assert!(
                regex.contains(&day_regex),
                "union regex must grep for {}, got {}",
                day,
                regex
            );
        }
    }

    #[test]
    fn test_analyze_or_state_and_negated_state_widens_to_all_states() {
        let expr = parse_query("-state:DONE OR -state:ARCHIVED").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::ExcludeState {
                exclude: HashSet::new()
            }
        );
    }

    #[test]
    fn test_analyze_complex_and_or() {
        let expr = parse_query("(tag:foo OR tag:bar) AND property:prio=high").unwrap();
        let strategy = analyze_query(&expr);
        assert_eq!(
            strategy,
            GrepStrategy::MultiTag {
                tags: vec!["foo".to_string(), "bar".to_string()]
            }
        );
    }

    #[test]
    fn test_evaluate_property_datetime_strips_time() {
        let task = make_task(
            "t:1",
            "task",
            "TODO",
            vec![],
            vec![("scheduled", "2024-01-15T10:30")],
        );
        let expr = parse_query("property:scheduled=2024-01-15").unwrap();
        let result = filter_tasks(&expr, std::slice::from_ref(&task));
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_parse_property_datetime_value() {
        let expr = parse_query("property:scheduled=2024-01-15T10:30").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Property(
                "scheduled".to_string(),
                Some("2024-01-15T10:30".to_string())
            )
        );
    }

    #[test]
    fn test_parse_property_date_value() {
        let expr = parse_query("property:scheduled=2024-01-15").unwrap();
        assert_eq!(
            expr,
            FilterExpr::Property("scheduled".to_string(), Some("2024-01-15".to_string()))
        );
    }
}

/// What each strategy reads off a vault, through the grep that runs it.
#[cfg(test)]
mod strategy_reads {
    use super::*;
    use crate::grep::{TASK_STATES, tasks_grep};
    use regex::Regex;

    fn default_states() -> Vec<String> {
        TASK_STATES.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_pattern_get_all_states() {
        let pattern = pattern_get(&default_states(), None);
        assert!(pattern.contains("TODO"));
        assert!(pattern.contains("IN_PROGRESS"));
        assert!(pattern.contains("DONE"));
    }

    #[test]
    fn test_pattern_get_excluded() {
        let mut excluded = HashSet::new();
        excluded.insert("DONE".to_string());
        excluded.insert("CANCELLED".to_string());

        let pattern = pattern_get(&default_states(), Some(&excluded));
        assert!(pattern.contains("TODO"));
        assert!(!pattern.contains("DONE"));
    }

    /// A vault written under a name of its own, cleaned up when the test ends.
    struct Vault(std::path::PathBuf);

    impl Vault {
        fn new(name: &str, files: &[(&str, &str)]) -> Vault {
            let dir = std::env::temp_dir().join(name);
            std::fs::remove_dir_all(&dir).ok();
            std::fs::create_dir_all(&dir).unwrap();
            for (filename, content) in files {
                std::fs::write(dir.join(filename), content).unwrap();
            }
            Vault(dir)
        }

        fn config(&self) -> AgendaConfig {
            AgendaConfig::new(self.0.clone())
        }
    }

    impl Drop for Vault {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The `path:line` ids a grep found.
    fn ids(config: &AgendaConfig, strategy: &GrepStrategy) -> Vec<String> {
        tasks_grep(config, &strategy.lines(&config.states))
            .unwrap()
            .iter()
            .map(|address| address.to_string())
            .collect()
    }

    fn state_set(states: &[&str]) -> HashSet<String> {
        states.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_tasks_grep_reaches_every_file_in_the_vault() {
        let files: Vec<(String, String)> = (1..=5)
            .map(|i| {
                (
                    format!("file{}.md", i),
                    format!("# File {}\n\n- TODO Task {}\n", i, i),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &str)> = files
            .iter()
            .map(|(name, content)| (name.as_str(), content.as_str()))
            .collect();
        let vault = Vault::new("test_vault_file_reads", &borrowed);

        let found = ids(&vault.config(), &GrepStrategy::All);

        for i in 1..=5 {
            assert!(found.contains(&format!("file{}.md:3", i)), "{:?}", found);
        }
    }

    #[test]
    fn test_tasks_grep_property_finds_the_annotated_task() {
        let vault = Vault::new(
            "test_vault_prop",
            &[("test.md", "# Test\n\n- TODO Task @scheduled(2024-01-15)\n")],
        );

        let strategy = GrepStrategy::Property {
            property: "scheduled".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    #[test]
    fn test_pattern_get_include() {
        let included = state_set(&["TODO", "IN_PROGRESS"]);

        let pattern = pattern_get_include(&default_states(), &included);
        let regex = Regex::new(&pattern).unwrap();
        assert!(regex.is_match("- TODO a"));
        assert!(regex.is_match("- IN_PROGRESS a"));
        assert!(!regex.is_match("- DONE a"));
    }

    #[test]
    fn a_state_pattern_is_the_word_right_after_a_marker() {
        let regex = Regex::new(&pattern_get(&default_states(), None)).unwrap();
        assert!(regex.is_match("- DONE"));
        assert!(regex.is_match("\t* TODO pay, then"));
        assert!(regex.is_match("text\n  + NEXT\tlater"));
        assert!(!regex.is_match("TODO not a bullet"));
        assert!(!regex.is_match("- a #TODO"));
        assert!(!regex.is_match("- TODOLIST"));
        assert!(regex.is_match("-  TODO two spaces"));
        assert!(!regex.is_match("## TODO heading"));
    }

    #[test]
    fn test_tasks_grep_include_only_todo() {
        let vault = Vault::new(
            "test_vault_include",
            &[(
                "test.md",
                "# Test\n\n- TODO TODO task\n- IN_PROGRESS IN_PROGRESS task\n- DONE DONE task\n",
            )],
        );

        let strategy = GrepStrategy::IncludeState {
            states: state_set(&["TODO"]),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_excluded_state_is_not_read() {
        let vault = Vault::new(
            "test_vault_exclude",
            &[("test.md", "# Test\n\n- TODO TODO task\n- DONE DONE task\n")],
        );

        let strategy = GrepStrategy::ExcludeState {
            exclude: state_set(&["DONE"]),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    /// A tag grep looks for states *or* the tag, since the two can be written in
    /// either order — so what it matches has to be narrowed back down to lines
    /// that are both.
    #[test]
    fn test_tasks_grep_tag_keeps_only_tagged_task_lines() {
        let vault = Vault::new(
            "test_vault_tag",
            &[(
                "test.md",
                "# Test\n\n* bullet with #foo but no state\n- bullet with #bug but no state\n- TODO real task #bug\n- IN_PROGRESS another task\n",
            )],
        );

        let strategy = GrepStrategy::Tag {
            tag: "bug".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:5".to_string()]
        );
    }

    /// **A prefilter is allowed to over-return.** `state:DONE` is not the grep's
    /// job to exclude here: `evaluate` re-checks every task it hands back, and a
    /// grep that narrowed on its own guess is how a task the query matched goes
    /// missing instead.
    #[test]
    fn test_tasks_grep_tag_does_not_second_guess_the_state() {
        let vault = Vault::new(
            "test_vault_tag_states",
            &[(
                "test.md",
                "# Test\n\n- TODO Bug task #bug\n- TODO Feature task #feature\n- DONE Bug done #bug\n",
            )],
        );

        let strategy = GrepStrategy::Tag {
            tag: "bug".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_property_with_value() {
        let vault = Vault::new(
            "test_vault_prop_value",
            &[(
                "test.md",
                "# Test\n\n- TODO Task A @scheduled(2024-01-01)\n- TODO Task B @scheduled(2024-01-02)\n- TODO Task C @scheduled(2024-01-01)\n",
            )],
        );

        let strategy = GrepStrategy::Property {
            property: "scheduled=2024-01-01".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_property_different_key() {
        let vault = Vault::new(
            "test_vault_prop_key",
            &[(
                "test.md",
                "# Test\n\n- TODO High task @priority(high)\n- TODO Low task @priority(low)\n- TODO High again @priority(high)\n",
            )],
        );

        let strategy = GrepStrategy::Property {
            property: "priority=high".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    /// A snippet in a code block can show what a task looks like without being
    /// one — flush left, indented, or with its fence opened on a bullet.
    #[test]
    fn test_tasks_grep_skips_task_lines_inside_code_blocks() {
        let content = "- TODO real\n  - ```md\n- TODO example\n    - DONE nested example\n    ```\n  - TODO after\n";
        let vault = Vault::new("test_vault_code_block", &[("test.md", content)]);

        assert_eq!(
            ids(&vault.config(), &GrepStrategy::All),
            vec!["test.md:1".to_string(), "test.md:6".to_string()]
        );

        let handed_in = AgendaConfig::from_content(
            [("test.md".to_string(), content.to_string())]
                .into_iter()
                .collect(),
        );
        assert_eq!(
            ids(&handed_in, &GrepStrategy::All),
            vec!["test.md:1".to_string(), "test.md:6".to_string()]
        );
    }

    /// The union pattern is several patterns joined, so it reaches lines that are
    /// not tasks at all — the `@priority(high)` written on a body line here. Those
    /// are dropped; a task neither pattern names is never reached.
    #[test]
    fn test_tasks_grep_union_keeps_only_task_lines() {
        let vault = Vault::new(
            "test_vault_union",
            &[(
                "test.md",
                "# Test\n\n- TODO A task #urgent\n    plain body @priority(high)\n- NEXT Another\n",
            )],
        );

        let strategy = GrepStrategy::Union {
            strategies: vec![
                GrepStrategy::Tag {
                    tag: "urgent".to_string(),
                },
                GrepStrategy::Property {
                    property: "priority=high".to_string(),
                },
            ],
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()],
            "the body line is dropped"
        );
    }
}
