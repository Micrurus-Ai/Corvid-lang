//! A function passed as a value, in native code: a named `calc` of any
//! type a named function can take and return, called through the name it
//! was passed under. Each program runs on both tiers and the binary's
//! allocations are counted, so a reference given and never released, or
//! released twice, fails the test.

use super::{assert_parity, assert_parity_bool};

/// The shape `std:ui`'s `recover_view` has: a `match` on a `Result` whose
/// `Err` arm calls the function it was passed, which takes a `String` and
/// returns a record.
const RECOVER: &str = "type View:\n    html: String\n\n\
calc shown(reason: String) -> View:\n    return View(\"<p>\" + reason + \"</p>\")\n\n\
calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:\n    recovered = match result:\n        Ok(content) -> content\n        Err(reason) -> render_error(reason)\n    return recovered\n\n\
calc found(ok: Bool) -> Result<View, String>:\n    if ok:\n        return Ok(View(\"<b>here</b>\"))\n    return Err(\"gone\")\n\n";

#[test]
fn a_named_function_passed_as_a_value_renders_the_error_arm() {
    assert_parity_bool(
        &format!("{RECOVER}agent main() -> Bool:\n    return recover(found(false), shown).html == \"<p>gone</p>\"\n"),
        true,
    );
}

#[test]
fn a_named_function_passed_as_a_value_is_not_called_on_the_ok_arm() {
    assert_parity_bool(
        &format!("{RECOVER}agent main() -> Bool:\n    return recover(found(true), shown).html == \"<b>here</b>\"\n"),
        true,
    );
}

/// The function called outside a `match`, with a name the caller goes on
/// using, a value made for the call, and a name used for the last time.
#[test]
fn a_function_value_is_given_each_kind_of_argument() {
    assert_parity_bool(
        "calc loud(text: String) -> String:\n    return text + \"!\"\n\n\
         calc twice(f: (String) -> String, text: String) -> String:\n    first = f(text)\n    second = f(text + \"?\")\n    return first + second + f(text)\n\n\
         agent main() -> Bool:\n    word = \"a\" + \"b\"\n    return twice(loud, word) == \"ab!ab?!ab!\"\n",
        true,
    );
}

/// A function that keeps what it is given (it returns its parameter) and
/// one that only reads it: the value's caller treats both alike.
#[test]
fn a_function_value_may_keep_or_only_read_its_argument() {
    assert_parity_bool(
        "calc same(text: String) -> String:\n    return text\n\n\
         calc size(text: String) -> Int:\n    return text.length()\n\n\
         calc kept(f: (String) -> String, text: String) -> String:\n    return f(text)\n\n\
         calc read(f: (String) -> Int, text: String) -> Int:\n    return f(text) + f(text)\n\n\
         agent main() -> Bool:\n    word = \"a\" + \"bc\"\n    return kept(same, word) == \"abc\" and read(size, word) == 6\n",
        true,
    );
}

/// Lists and records go through a function value as arguments and results,
/// with numbers beside them.
#[test]
fn a_function_value_takes_and_returns_lists_and_records() {
    assert_parity(
        "type Pair:\n    name: String\n    count: Int\n\n\
         calc grown(pair: Pair, by: Int, more: List<String>) -> List<String>:\n    return more + [pair.name, by.to_string()]\n\n\
         calc run(f: (Pair, Int, List<String>) -> List<String>) -> Int:\n    out = f(Pair(\"p\", 1), 2, [\"x\"])\n    return out.length()\n\n\
         agent main() -> Int:\n    return run(grown)\n",
        3,
    );
}

/// The integer shape native code already ran still runs.
#[test]
fn an_integer_function_value_still_runs() {
    assert_parity(
        "calc inc(n: Int) -> Int:\n    return n + 1\n\n\
         calc apply(f: (Int) -> Int, x: Int) -> Int:\n    return f(x) + [1, 2].map(inc).length()\n\n\
         agent main() -> Int:\n    return apply(inc, 2)\n",
        5,
    );
}

/// A function that never reads what it is given still ends it: the value
/// made for the call and the name passed on are each released once.
#[test]
fn a_function_value_that_ignores_its_argument_releases_it() {
    assert_parity(
        "calc ignore(text: String) -> Int:\n    return 7\n\n\
         calc run(f: (String) -> Int, text: String) -> Int:\n    return f(text) + f(text + \"!\")\n\n\
         agent main() -> Int:\n    word = \"a\" + \"b\"\n    return run(ignore, word)\n",
        14,
    );
}

/// A function value that returns nothing is called for the call alone.
#[test]
fn a_function_value_may_return_nothing() {
    assert_parity(
        "calc quiet(text: String) -> Nothing:\n    return\n\n\
         calc run(f: (String) -> Nothing, text: String) -> Int:\n    f(text)\n    f(text + \"!\")\n    return text.length()\n\n\
         agent main() -> Int:\n    word = \"a\" + \"b\"\n    return run(quiet, word)\n",
        2,
    );
}

/// A lambda that takes text and returns a record, passed where a named
/// function was: `recover`'s error arm.
#[test]
fn a_lambda_renders_the_error_arm() {
    assert_parity_bool(
        &format!("{RECOVER}agent main() -> Bool:\n    return recover(found(false), reason -> View(\"<i>\" + reason + \"</i>\")).html == \"<i>gone</i>\" and recover(found(true), reason -> View(reason)).html == \"<b>here</b>\"\n"),
        true,
    );
}

/// A lambda holds text, a record and a list from the function that made
/// it, is called twice, and what it held is whole afterwards.
#[test]
fn a_lambda_holds_text_a_record_and_a_list() {
    assert_parity_bool(
        "type Tag:\n    name: String\n\n\
         calc twice(f: (String) -> String) -> String:\n    return f(\"a\") + f(\"b\")\n\n\
         agent main() -> Bool:\n    prefix = \"<\" + \"<\"\n    tag = Tag(\"t\" + \"1\")\n    words = [\"x\", \"y\"]\n    out = twice(text -> prefix + text + tag.name + words[1])\n    return out == \"<<at1y<<bt1y\" and prefix + tag.name + words[0] == \"<<t1x\"\n",
        true,
    );
}

/// A lambda bound to a name and called by it, one that ignores its
/// argument, and one that returns what it was given.
#[test]
fn a_lambda_bound_to_a_name_is_called_by_it() {
    assert_parity_bool(
        "agent main() -> Bool:\n    mark = \"!\" + \"!\"\n    loud: (String) -> String = text -> text + mark\n    same: (String) -> String = text -> text\n    fixed: (String) -> String = text -> mark\n    word = \"a\" + \"b\"\n    return loud(word) + same(word) + fixed(word) + loud(word + \"c\") == \"ab!!ab!!abc!!\"\n",
        true,
    );
}

/// A lambda that takes a record and a list and returns a number, and one
/// that returns a list.
#[test]
fn a_lambda_takes_records_and_lists() {
    assert_parity(
        "type Pair:\n    name: String\n    count: Int\n\n\
         calc run(f: (Pair, List<String>) -> Int, g: (Pair) -> List<String>) -> Int:\n    pair = Pair(\"p\", 2)\n    return f(pair, g(pair)) + f(Pair(\"q\", 5), [\"z\"])\n\n\
         agent main() -> Int:\n    extra = [\"e\"]\n    return run((pair, names) -> pair.count + names.length(), pair -> extra + [pair.name, pair.name])\n",
        11,
    );
}

/// A lambda whose body calls an agent, with text held and text given.
#[test]
fn a_lambda_calls_an_agent_with_what_it_holds() {
    assert_parity(
        "agent hello(who: String, mark: String) -> String:\n    return \"hi \" + who + mark\n\n\
         calc size(f: (String) -> String) -> Int:\n    return f(\"ab\").length() + f(\"c\").length()\n\n\
         agent main() -> Int:\n    mark = \"!\" + \"?\"\n    return size(who -> hello(who, mark)) + mark.length()\n",
        15,
    );
}

/// A lambda that gives nothing back is called for what its body does.
#[test]
fn a_lambda_that_gives_nothing_back_is_called() {
    assert_parity(
        "agent note(text: String, mark: String) -> Nothing:\n    kept = text + mark\n\n\
         calc twice(f: (String) -> Nothing) -> Int:\n    f(\"a\")\n    f(\"b\")\n    return 2\n\n\
         agent main() -> Int:\n    mark = \"!\"\n    return twice(text -> note(text, mark)) + mark.length()\n",
        3,
    );
}
