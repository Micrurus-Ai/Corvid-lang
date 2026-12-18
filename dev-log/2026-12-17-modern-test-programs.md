# Use current function syntax in driver examples

The builtin examples compiled with deprecated syntax because lowering alone did not check warnings. The two regression assertions failed on the old declarations and lambdas. Converted 12 declarations and 16 lambdas across builtin methods, imported sum types and alias refinements. All 49 tests in the three changed targets and the two compatibility targets passed. No native builds or workspace suite ran for this fixture change. Other fixtures and Python signatures remain on the issue.
