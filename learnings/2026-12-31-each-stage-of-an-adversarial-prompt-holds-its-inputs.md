# Each stage of an adversarial prompt holds its inputs

A prompt that an `adversarial:` prompt asks is held to its parameters' `where` rules under `corvid run` and `corvid serve`, as it was in a built program. An earlier stage's answer that breaks one stops the call before the next model is asked.
