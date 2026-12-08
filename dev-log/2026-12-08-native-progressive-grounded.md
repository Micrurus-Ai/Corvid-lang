### A progressive prompt with a grounded argument runs natively, and native grounded answers carry their own confidence

**The clause.** A `progressive:` prompt whose arguments hold a grounded value was refused natively. On the interpreter, its stages compare the answer's confidence capped by the grounded arguments' own (`composed_confidence`), which native code did not read.
- A new runtime export, `corvid_grounded_value_confidence`, reads a native grounded value's confidence from its attestation, which is keyed by the value itself.
- The lowering passes the least of those confidences and the declared confidence as the cap. It does this for every prompt, as the interpreter caps every prompt's result.

**Found and fixed.** The new both-tiers test failed natively: the interpreter escalated and native code did not. The cause was older and broader.
- Native code attested every grounded prompt answer with the prompt's declared confidence, a constant.
- The interpreter attests it with the answer's own confidence: the model's, capped by the declaration and the grounded arguments.
- So natively a grounded answer looked as sure as its prompt's declaration however unsure the model was, and a later decision on that confidence (a stage, a floor, a judge) differed between tiers.
- **Fix:** a grounded answer now asks the call for its confidence through the export's existing `answer_facts` slot. The slot is pre-filled with the cap, so a path that reports nothing keeps the old value. The answer is attested with that confidence.

**Proof:** `progressive_stages_count_a_grounded_arguments_confidence_alike`.
- A grounded `find` answers at 0.5, and a progressive `answer(found)` gets 0.95 from its model.
- Both tiers record the escalation at 0.5 below 0.9, with the same answer and every allocation released.
- The tier picker's test now expects the program to run natively.
