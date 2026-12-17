### A local model for what nobody recorded

A new project answers its AI step from recorded answers, with no key. For anything nobody recorded, such as what a person types, name a model on your own computer:

```toml
[models]
answers = "recorded"
unrecorded = "ollama:llama3.2"
```

A recorded answer is still used first. A new question is asked of the model named, through Ollama, with no key. Only a local model is accepted on this line.
