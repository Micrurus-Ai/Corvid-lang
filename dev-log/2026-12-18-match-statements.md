# Returning from a standalone match

Draft for 0.2.7, following the [statement arm proposal](../docs/proposals/statements-in-a-match-arm.md). The parser recognizes explicit returns, local bindings and conditional returns. Both engines use the existing match for selection and guards. The compiler checks the results together and turns a multi-step arm into a private calculation with ordinary local bindings and branches.

## Tested

Before this change the delivery and parcel programs failed at the arrow. The first implementation let a name escape into an adjacent arm. The failing test led to a separate scope for each new arm and each step inside it. The original expression form keeps its scope rules. After rebuilding the compiler and runtime together, both engines agree on collection and two delivery distances, a text payload after a failed guard and a single SQLite write when matching a call. Tests also cover coverage, a missing return and both value-position errors.

## Not tested

Branches that continue after the match, general assignments, calls inside returning blocks, approval boundaries, nested statement matches and editor behavior remain open. The draft limits these blocks to simple operands so moving work into a private calculation cannot transfer authority. No release checklist change.
