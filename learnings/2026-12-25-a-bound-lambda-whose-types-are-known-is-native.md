# A bound lambda whose types are known is native

`loud = text -> text + "!"`, called as `loud("a")` or with a name bound before it, now builds to native code and gives the interpreter's answer. When a call does not say the parameter's type, for example when its argument is another call, `corvid build` refuses it and says the type to write: `loud: (String) -> String = text -> text + "!"`.
