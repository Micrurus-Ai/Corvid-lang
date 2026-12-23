# `%` on a `Float` gives the exact remainder in a built program

`a % b` on two `Float`s gives the exact remainder, with the sign of `a`, on `corvid run` and in a built program alike. A built program used to divide first, so `1e17 % 3.0` was `0.0` where the interpreter gave `1.0`, `-0.0 % 1.0` lost its sign, and `1e308 % 1e-10` was minus infinity.
