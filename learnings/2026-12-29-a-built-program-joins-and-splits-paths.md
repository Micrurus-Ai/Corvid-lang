# A built program joins and splits paths

`std:path` runs in a built program as it does with `corvid run`: `path_join`, `path_parent`, `path_filename`, `path_extension` and `path_is_absolute` give the same answers from the same code. `corvid build` used to refuse them.
