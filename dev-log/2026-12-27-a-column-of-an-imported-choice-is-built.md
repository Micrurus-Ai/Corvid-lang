# A column of an imported choice is built: a test of tester 3's program

Readiness 691. Tester 3's plain `corvid build`, on 6ab945b, refused a club server. Its `Book` table has `genre: Option<Genre>`, with `Genre` a choice imported from `club.cor`. The refusal said the column "holds a `Grounded` value, whose sources native code does not store yet". The program holds no `Grounded` anywhere.

## Finding the cause

- A reconstruction from the report built on main, so at first it looked fixed, but not by what.
- Desktop recovered the program the build refused from the tester's transcript. The refusal was the route runner's check on `action suggest_book`'s `Book.add`.
- The first suspect was #1475, which changed how an imported record is judged. With its rule set back, the program still passed on main, so #1475 is not the fix.
- The test, run in a worktree of its own, fails on a8b053c4d~1 with the tester's exact words and passes on a8b053c4d (#1453, "The native check judges the program code generation lowers"). The old check judged the program before code generation's rewrites, in which the choice's type is not what it becomes.

## What changed

No code. The recovered program (its Python import left out, since the refusal does not depend on it) is kept in `crates/corvid-driver/src/build/testdata/a_column_of_an_imported_choice`. `a_column_of_an_imported_choice_is_served_by_native_code` holds it against the route runner's check, which is the check that refused it. Ticked here too: 659 (#1471) and 663 (#1470), whose fixes have merged. Filed: 444, 446 and 448.

## Tested

- The new test passes on main and fails on the commit before #1453.
- driver lib, the launch check.

Not tested: a full `corvid build --target server` of the program in a test, which needs cargo. The check it holds is the one that refused the build.
