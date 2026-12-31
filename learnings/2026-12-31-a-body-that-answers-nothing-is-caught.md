# A body that answers nothing is caught

An agent, `calc`, action or route that says it returns a value must `return` one. A last line that is only a value, a `match` for example, is worked out and dropped: write `return match id:`. A body with no `return` is refused with E0276. One that returns on some paths and can end on another is warned about with W0217, and will be refused in a release on or after 2027-06-30. A body that answers nothing says `-> Nothing`.
