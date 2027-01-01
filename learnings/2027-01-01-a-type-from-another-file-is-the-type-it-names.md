# Types can live in the file that suits them

A record, a choice or an error type does the same wherever it is declared. Put an error type with its `@status` lines in `errors.cor`, import it, and a route that returns it answers with those statuses. A live page can keep an imported record in `browser state`.
