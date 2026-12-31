# A saved answer costs nothing

With `cacheable: true`, a prompt asked the same thing again gives the answer it saved. No model is asked, so a `@budget` is charged nothing for it, on `corvid run`, in a built program and in a replay. The worst case the compiler works out still counts every call as asked, since it cannot know which will repeat.
