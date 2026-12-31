# An answer is plain where a plain value is taken

A model's answer can be used where a plain value is taken, whatever source or confidence it carries: as a bound of `range`, in `from_json`, in a record's or a case's field, with `Type.field.check`, or added to a map's item. Its source and its confidence end there. A rule is asked of the value itself, so a blank answer does not pass `not_blank`.
