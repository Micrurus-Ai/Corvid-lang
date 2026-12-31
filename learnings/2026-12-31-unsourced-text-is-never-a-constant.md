# Unsourced text is never taken for a constant

Text a program writes itself can stand beside a `Grounded` value without ending its sources, also under a name: `head = "Summary: "`, then `head + doc`. The name must hold nothing else. Taking a record apart into it, `Note { text: head } = note`, is a write, and the result is then refused as `Grounded` (E0267). A named list counts only while it is read: once it is passed to an agent, put in a record or written into under another name, it can hold anything. Write the list in place where you need it: `["bird"] + doc`.
