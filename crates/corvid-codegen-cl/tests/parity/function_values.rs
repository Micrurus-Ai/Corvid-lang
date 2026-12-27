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

/// A lambda bound to a name with no type written, whose calls fix its
/// parameter's type (a literal and a name bound before it), and one that
/// calls an agent with its type written.
#[test]
fn a_lambda_bound_without_its_type_is_called_by_it() {
    assert_parity_bool(
        "agent doubled(n: Int) -> Int:\n    return n * 2\n\n\
         agent main() -> Bool:\n    mark = \"!\" + \"!\"\n    word = \"a\" + \"b\"\n    loud = text -> text + mark\n    twice: (Int) -> Int = n -> doubled(n)\n    return loud(\"x\") + loud(word) == \"x!!ab!!\" and twice(2) + twice(doubled(1)) == 8\n",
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

/// A lambda whose body calls an agent, with text held and text given. A
/// function value that does things may be given to a built-in method such
/// as `map`, never to a function of the program's.
#[test]
fn a_lambda_calls_an_agent_with_what_it_holds() {
    assert_parity(
        "agent hello(who: String, mark: String) -> String:\n    return \"hi \" + who + mark\n\n\
         agent main() -> Int:\n    mark = \"!\" + \"?\"\n    said = [\"ab\", \"c\"].map(who -> hello(who, mark))\n    return said[0].length() + said[1].length() + mark.length()\n",
        15,
    );
}

/// A lambda that gives nothing back is called for what its body does.
#[test]
fn a_lambda_that_gives_nothing_back_is_called() {
    assert_parity(
        "calc note(text: String, mark: String) -> Nothing:\n    kept = text + mark\n\n\
         calc twice(f: (String) -> Nothing) -> Int:\n    f(\"a\")\n    f(\"b\")\n    return 2\n\n\
         agent main() -> Int:\n    mark = \"!\"\n    return twice(text -> note(text, mark)) + mark.length()\n",
        3,
    );
}

/// A function chosen from a list is called where it is read.
#[test]
fn a_function_read_from_a_list_is_called() {
    assert_parity(
        "calc double(n: Int) -> Int:\n    return n * 2\n\n\
         calc square(n: Int) -> Int:\n    return n * n\n\n\
         agent main() -> Int:\n    steps = [double, square]\n    return steps[0](5) + steps[1](5) + steps[0](1)\n",
        37,
    );
}

/// A function kept in a record's field is called through the field, and
/// one a function returns is called at once.
#[test]
fn a_function_in_a_record_and_one_returned_are_called() {
    assert_parity_bool(
        "type Page:\n    title: String\n    render: (String) -> String\n\n\
         calc plain(text: String) -> String:\n    return \"<p>\" + text + \"</p>\"\n\n\
         calc pick(mark: String) -> (String) -> String:\n    return text -> text + mark\n\n\
         agent main() -> Bool:\n    page = Page(\"t\", plain)\n    render = page.render\n    mark = \"!\" + \"?\"\n    return render(page.title) + pick(mark)(\"a\") + pick(mark)(\"b\") == \"<p>t</p>a!?b!?\"\n",
        true,
    );
}

/// Lambdas kept in a list, each holding text, are called more than once,
/// and the list is still whole afterwards.
#[test]
fn lambdas_in_a_list_are_called_more_than_once() {
    assert_parity_bool(
        "agent main() -> Bool:\n    mark = \"!\" + \"?\"\n    word = \"a\" + \"b\"\n    endings: List<(String) -> String> = [text -> text + mark, text -> mark + text]\n    return endings[0](word) + endings[1](word) + endings[0](word + \"c\") + endings.length().to_string() == \"ab!?!?ababc!?2\"\n",
        true,
    );
}

/// A function a call returns is called with a record and gives one back.
#[test]
fn a_returned_function_takes_and_gives_a_record() {
    assert_parity(
        "type Pair:\n    name: String\n    count: Int\n\n\
         calc bump(by: Int) -> (Pair) -> Pair:\n    return pair -> Pair(pair.name + \"+\", pair.count + by)\n\n\
         agent main() -> Int:\n    first = bump(2)(Pair(\"p\", 1))\n    second = bump(first.count)(first)\n    return second.count + second.name.length()\n",
        9,
    );
}

/// A call of a function that is not a name, in a `match` arm.
#[test]
fn a_function_read_from_a_list_is_called_in_a_match_arm() {
    assert_parity(
        "calc size(text: String) -> Int:\n    return text.length()\n\n\
         calc measured(result: Result<Int, String>, sizes: List<(String) -> Int>) -> Int:\n    found = match result:\n        Ok(n) -> n\n        Err(reason) -> sizes[0](reason)\n    return found\n\n\
         agent main() -> Int:\n    return measured(Err(\"gone\"), [size]) + measured(Ok(3), [size])\n",
        7,
    );
}

/// `map` and `filter` on a list of text with a lambda that holds text.
#[test]
fn map_and_filter_run_on_a_list_of_text() {
    assert_parity_bool(
        "agent main() -> Bool:\n    mark = \"!\" + \"?\"\n    names = [\"a\" + \"b\", \"c\", \"de\" + \"f\"]\n    loud = names.map(name -> name + mark)\n    long = names.filter(name -> name.length() > 1)\n    return loud[0] + loud[1] + loud[2] + \"|\" + long[0] + long[1] + \"|\" + long.length().to_string() + names.length().to_string() == \"ab!?c!?def!?|abdef|23\"\n",
        true,
    );
}

/// A `map` whose answers are of the list's own element type writes them
/// into a copy of the list made for it, never into the list: the list
/// mapped, and another name for it, keep their items, on both tiers.
#[test]
fn map_leaves_the_list_it_maps_and_its_other_names_as_they_were() {
    assert_parity_bool(
        "agent main() -> Bool:\n    names = [\"a\" + \"\", \"b\" + \"\"]\n    same = names\n    loud = names.map(name -> name + \"!\")\n    again = loud.map(name -> name + \"?\")\n    return names[0] + names[1] + same[0] + same[1] + \"|\" + loud[0] + loud[1] + \"|\" + again[0] + again[1] + \"|\" + names.length().to_string() + loud.length().to_string() == \"abab|a!b!|a!?b!?|22\"\n",
        true,
    );
}

/// A `filter` moves each kept item forward in a copy made for it and cuts
/// the copy to what it kept, releasing the rest: the list filtered, and
/// another name for it, keep every item, and nothing is left unreleased
/// (the leak check), when some, none and all of the items are kept.
#[test]
fn filter_leaves_the_list_it_filters_as_it_was_and_releases_what_it_drops() {
    assert_parity_bool(
        "agent main() -> Bool:\n    names = [\"ann\" + \"\", \"bo\" + \"\", \"cy\" + \"\", \"dee\" + \"\", \"ed\" + \"\"]\n    same = names\n    long = names.filter(name -> name.length() > 2)\n    none = names.filter(name -> name == \"zed\")\n    every = names.filter(name -> name.length() > 0)\n    short = long.filter(name -> name.length() < 3)\n    return long[0] + long[1] + \"|\" + names[0] + names[1] + names[2] + names[3] + names[4] + \"|\" + same[1] + \"|\" + long.length().to_string() + none.length().to_string() + every.length().to_string() + short.length().to_string() + every[4] == \"anndee|annbocydeeed|bo|2050ed\"\n",
        true,
    );
}

/// `filter` on a list of records keeps the records it keeps, in order.
#[test]
fn filter_keeps_records_in_their_order() {
    assert_parity(
        "type Card:\n    owner: String\n    points: Int\n\n\
         agent main() -> Int:\n    cards = [Card(\"ana\" + \"\", 2), Card(\"bo\" + \"\", 5), Card(\"cy\" + \"\", 7), Card(\"di\" + \"\", 1)]\n    high = cards.filter(card -> card.points > 1)\n    return high[0].points * 100 + high[1].points * 10 + high[2].points + high.length() * 1000 + cards.length() * 10000\n",
        43257,
    );
}

/// The same for a list of numbers with a decimal point, whose answers are
/// written over the items they came from.
#[test]
fn map_writes_a_list_of_floats_into_its_own_copy() {
    assert_parity_bool(
        "agent main() -> Bool:\n    sizes = [1.5, 2.5, 4.0]\n    doubled = sizes.map(size -> size * 2.0)\n    return doubled[0] + doubled[1] + doubled[2] == 16.0 and sizes[0] + sizes[1] + sizes[2] == 8.0 and doubled.length() == 3\n",
        true,
    );
}

/// `map` from records to text and to numbers, with a named function.
#[test]
fn map_runs_on_a_list_of_records() {
    assert_parity(
        "type Pair:\n    name: String\n    count: Int\n\n\
         calc named(pair: Pair) -> String:\n    return pair.name\n\n\
         agent main() -> Int:\n    pairs = [Pair(\"p\" + \"q\", 2), Pair(\"r\", 5)]\n    names = pairs.map(named)\n    counts = pairs.map(pair -> pair.count)\n    return names[0].length() + names.length() + counts[1] + pairs.length()\n",
        11,
    );
}

/// `any` and `all` stop at the first answer that settles them; `fold`
/// builds text from a list of text.
#[test]
fn any_all_and_fold_run_on_a_list_of_text() {
    assert_parity_bool(
        "agent main() -> Bool:\n    names = [\"a\" + \"b\", \"c\"]\n    joined = names.fold(\">\" + \"\", (so_far, name) -> so_far + name)\n    some = names.any(name -> name == \"c\")\n    every = names.all(name -> name.length() > 1)\n    none = names.any(name -> name == \"z\")\n    return joined == \">abc\" and some and not every and not none\n",
        true,
    );
}

/// The same methods on an empty list.
#[test]
fn list_methods_with_a_function_run_on_an_empty_list() {
    assert_parity(
        "agent main() -> Int:\n    names: List<String> = []\n    loud = names.map(name -> name + \"!\")\n    kept = names.filter(name -> name == \"a\")\n    total = names.fold(7, (so_far, name) -> so_far + name.length())\n    return loud.length() + kept.length() + total\n",
        7,
    );
}

/// A function that adds to the list it is mapping sees the list as it
/// was when the method began, on both tiers: the items it added are not
/// mapped, and the list keeps them afterwards.
#[test]
fn a_function_that_adds_to_the_list_it_maps_sees_the_list_as_it_was() {
    assert_parity(
        "agent grow(names: List<String>, name: String) -> String:\n    names.append(name + \"+\")\n    return name + \"!\"\n\n\
         agent main() -> Int:\n    names = [\"a\" + \"\", \"b\"]\n    loud = names.map(name -> grow(names, name))\n    kept = names.filter(name -> grow(names, name).length() > 1)\n    return loud.length() * 100 + kept.length() * 10 + names.length()\n",
        248,
    );
}

/// A lambda that reads names from around it, written into the loop: text,
/// a number and a list it captures are read as they were, on both tiers,
/// and every one is let go once.
#[test]
fn list_methods_with_a_lambda_that_reads_names_around_it() {
    assert_parity(
        "type Card:\n    owner: String\n    points: Int\n\n\
         agent main() -> Int:\n    owner = \"ana\" + \"\"\n    bonus = 3\n    seen = [\"x\" + \"\"]\n    cards = [Card(\"ana\" + \"\", 2), Card(\"bo\" + \"\", 5), Card(\"ana\" + \"\", 7)]\n    mine = cards.filter(c -> c.owner == owner)\n    raised = mine.map(c -> c.points + bonus)\n    total = raised.fold(bonus, (sum, p) -> sum + p * bonus)\n    some = cards.any(c -> c.owner == owner and c.points > bonus)\n    every = cards.all(c -> c.points > seen.length())\n    named = cards.map(c -> c.owner + owner)\n    flags = 0\n    if some and every:\n        flags = 1000\n    return total * 100 + mine.length() * 10 + named.length() + flags\n",
        5823,
    );
}

/// A lambda bound to a name with no type written, called with names bound
/// after it and before the call, on both tiers.
#[test]
fn a_lambda_bound_without_its_type_reads_a_name_bound_before_its_call() {
    assert_parity_bool(
        "agent main() -> Bool:\n    mark = \"!\" + \"\"\n    loud = text -> text + mark\n    word = \"a\" + \"b\"\n    size = text -> text.length()\n    other = word + \"z\"\n    return loud(word) == \"ab!\" and size(other) == 3\n",
        true,
    );
}

/// A lambda bound to a name with no type written, called with what a
/// `calc` and an `agent` answer, on both tiers.
#[test]
fn a_lambda_bound_without_its_type_reads_what_a_call_answers() {
    assert_parity_bool(
        "calc greeting() -> String:\n    return \"a\" + \"b\"\n\nagent measure(word: String) -> Int:\n    return word.length()\n\nagent main() -> Bool:\n    mark = \"!\" + \"\"\n    loud = text -> text + mark\n    twice = n -> n * 2\n    return loud(greeting()) == \"ab!\" and twice(measure(greeting())) == 4\n",
        true,
    );
}
