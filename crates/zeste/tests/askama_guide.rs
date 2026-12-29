//! The book's guide to askama ("Pages", "Templates: askama") checked on
//! the askama zeste's tests build with: each syntax the guide shows, and
//! what it renders. Not zeste's code: the guide's truth.

use askama::Template;

#[derive(Template)]
#[template(ext = "html", source = r#"{{ text }}|{{ text|safe }}|{{ n }}"#)]
struct Escaped {
    text: &'static str,
    n: i32,
}

#[test]
fn what_is_escaped() {
    let html = Escaped {
        text: r#"<a href="x">'&'</a>"#,
        n: -3,
    }
    .render()
    .unwrap();
    assert_eq!(
        html,
        r#"&#60;a href=&#34;x&#34;&#62;&#39;&#38;&#39;&#60;/a&#62;|<a href="x">'&'</a>|-3"#
    );
}

#[derive(Template)]
#[template(
    ext = "html",
    source = r#"{{ name|upper }} {{ name|capitalize }} {{ "un TEXTE"|title }} [{{ "  x  "|trim }}] {{ long|truncate(5) }} {{ long|wordcount }}
{{ 1|pluralize("pain", "pains") }} {{ 3|pluralize("pain", "pains") }} {{ 2|pluralize }}
{{ price|fmt("{:.2}") }} {{ "{} / {}"|format(a, b) }} {{ list|join(", ") }}
{{ empty|assigned_or("—") }} {{ missing|defined_or("—") }} {{ 1024|filesizeformat }} {{ "a b/c"|urlencode }} {{ "a b/c"|urlencode_strict }}
{{ lines|linebreaksbr }}"#
)]
struct Filters {
    name: &'static str,
    long: &'static str,
    price: f64,
    a: u32,
    b: u32,
    list: Vec<&'static str>,
    empty: &'static str,
    lines: &'static str,
}

#[test]
fn the_filters() {
    let html = Filters {
        name: "pain",
        long: "farine de seigle",
        price: 3.5,
        a: 1,
        b: 2,
        list: vec!["a", "b"],
        empty: "",
        lines: "a\nb",
    }
    .render()
    .unwrap();
    let want = "PAIN Pain Un Texte [x] farin... 3\n\
                pain pains s\n\
                3.50 1 / 2 a, b\n\
                — — 1.02 kB a%20b/c a%20b%2Fc\n\
                a<br/>b";
    assert_eq!(html, want);
}

#[allow(dead_code)]
enum Status {
    Ready,
    Late(u32),
    Cancelled { reason: String },
    Pending,
}

#[derive(Template)]
#[template(
    ext = "html",
    source = r#"{% match status %}{% when Status::Ready %}prête{% when Status::Late with (minutes) %}{{ minutes }} min{% when Status::Cancelled { reason } %}annulée : {{ reason }}{% else %}en cours{% endmatch %}|{% if n == 0 %}zéro{% else if n == 1 %}un{% elif n == 2 %}deux{% else %}plus{% endif %}|{% if let Some(e) = error %}{{ e }}{% endif %}"#
)]
struct Conditions {
    status: Status,
    n: u32,
    error: Option<&'static str>,
}

#[test]
fn conditions_and_matches() {
    let render = |status, n, error| Conditions { status, n, error }.render().unwrap();
    assert_eq!(render(Status::Ready, 0, None), "prête|zéro|");
    assert_eq!(render(Status::Late(5), 1, Some("x")), "5 min|un|x");
    let cancelled = Status::Cancelled {
        reason: "four".into(),
    };
    assert_eq!(render(cancelled, 2, None), "annulée : four|deux|");
    assert_eq!(render(Status::Pending, 9, None), "en cours|plus|");
}

#[derive(Template)]
#[template(
    ext = "html",
    source = r#"{% for x in xs if **x % 2 == 1 %}{{ loop.index }}:{{ x }}{% if !loop.last %},{% endif %}{% endfor %}|{% for x in xs %}{% if *x == 3 %}{% break %}{% endif %}{{ x }}{% endfor %}|{% for (k, v) in pairs %}{{ k }}={{ v }};{% endfor %}|{% for i in 1..=3 %}{{ i }}{% endfor %}|{% for x in none %}{{ x }}{% else %}vide{% endfor %}|{% let mut count = 0 %}{% for x in xs %}{% mut count += x %}{% endfor %}{{ count }}|{% let title %}Nos {{ kind }}{% endlet %}{{ title }}|{% filter upper %}bas{% endfilter %}|{% raw %}{{ x }}{% endraw %}|{{ first ~ " " ~ last }}|{{ n as f64 / 2.0 }}|{{ x is defined }}"#
)]
struct Loops {
    xs: Vec<u32>,
    pairs: Vec<(&'static str, u32)>,
    none: Vec<u32>,
    kind: &'static str,
    first: &'static str,
    last: &'static str,
    n: u32,
}

#[test]
fn loops_and_variables() {
    let html = Loops {
        xs: vec![1, 2, 3, 4, 5],
        pairs: vec![("a", 1)],
        none: vec![],
        kind: "pains",
        first: "Jeanne",
        last: "D.",
        n: 3,
    }
    .render()
    .unwrap();
    assert_eq!(
        html,
        "1:1,2:3,3:5|12|a=1;|123|vide|15|Nos pains|BAS|{{ x }}|Jeanne D.|1.5|false"
    );
}

#[derive(Template)]
#[template(
    ext = "html",
    source = r#"{% macro field(name, label = "") %}<label>{{ label }}<input name="{{ name }}"></label>{% endmacro %}{% macro card(title) %}<section><h2>{{ title }}</h2>{{ caller() }}</section>{% endmacro %}{{ field("count") }}{{ field(name = "n", label = "Nombre") }}{% call card("Seigle") %}<p>noix</p>{% endcall %}"#
)]
struct Macros;

#[test]
fn macros() {
    assert_eq!(
        Macros.render().unwrap(),
        r#"<label><input name="count"></label><label>Nombre<input name="n"></label><section><h2>Seigle</h2><p>noix</p></section>"#
    );
}

#[derive(Template)]
#[template(
    ext = "html",
    source = "<ul>\n{%- for x in xs %}\n  <li>{{ x }}</li>\n{%- endfor %}\n</ul>"
)]
struct Whitespace {
    xs: Vec<u32>,
}

#[test]
fn whitespace() {
    assert_eq!(
        Whitespace { xs: vec![1, 2] }.render().unwrap(),
        "<ul>\n  <li>1</li>\n  <li>2</li>\n</ul>"
    );
}
