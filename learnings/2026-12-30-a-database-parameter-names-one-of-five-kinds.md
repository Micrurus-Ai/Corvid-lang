# A database parameter names one of five kinds

Bind values to a `std:db` statement with `db_param_int`, `db_param_float`, `db_param_text`, `db_param_bool` and `db_param_null`. A `DbParam` made another way, with a kind that is none of the five, is refused: `db_query` and `db_execute` answer an `Err` that names the parameter and the kinds, and the database is not touched. See [std:db](../docs/reference/stdlib/db.md).
