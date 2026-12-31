# A prompt sends an image that may be left out, and a list of images

A prompt can take `Option<PromptImage>` or `List<PromptImage>`, and the model sees the pictures: `Some` sends its picture, `None` sends none, and a list sends each in order. In the text, `[image]` stands for each. Give a list `where len_between(1, N)`, so that a `@budget` knows its most.
