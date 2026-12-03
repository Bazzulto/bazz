# 15. Math and Random

```bazz
var hypotenuse = Math.Sqrt(3.0 * 3.0 + 4.0 * 4.0)   // 5.0

var dice = new Random(42)
Console.WriteLine(dice.Next(1, 7))   // 1, on every machine, every time
```

Two classes of `Bazzulto`, so you use them without an `import`: `Math`,
the functions of arithmetic beyond the operators, and `Random`, numbers
you cannot guess, or that you can repeat when you want to.

Not implemented yet: neither class exists in the compiler today.

## Math

A class with only static members, as `Console` is: `new Math()` is error
E0047. Most functions come twice, for an Int and for a Float
([overloading](04-declarations.md#overloading)): `Math.Abs(-3)` is the Int
`3`, and `Math.Abs(-3.5)` is the Float `3.5`. A function that exists only
for Floats still takes an Int, which becomes a Float
([chapter 3](03-types.md#converting-between-numbers)): `Math.Sqrt(16)` is
`4.0`.

### Constants

| Member | Signature | What it is |
|--------|-----------|------------|
| `PI` | `static readonly PI: Float` | π, the Float closest to 3.141592653589793 |
| `E` | `static readonly E: Float` | e, the Float closest to 2.718281828459045 |

They are written in UPPER_CASE, as every constant is
([chapter 2](02-lexical-structure.md)).

### Comparing and clamping

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Abs` | `static Abs(x: Int) Int`, `static Abs(x: Float) Float` | the value without its sign; for the smallest Int, whose opposite does not fit, throws an `OverflowError` |
| `Sign` | `static Sign(x: Int) Int`, `static Sign(x: Float) Int` | `-1`, `0` or `1`; throws an `ArgumentError` for a `NaN`, which has no sign |
| `Min` | `static Min(a: Int, b: Int) Int`, `static Min(a: Float, b: Float) Float` | the smaller value; for Floats, `NaN` when either is `NaN` |
| `Max` | `static Max(a: Int, b: Int) Int`, `static Max(a: Float, b: Float) Float` | the larger value; for Floats, `NaN` when either is `NaN` |
| `Clamp` | `static Clamp(x: Int, min: Int, max: Int) Int`, and the same for Float | `x` kept between `min` and `max`: `min` when it is below, `max` when it is above; throws an `ArgumentError` when `min` is greater than `max` |

For Floats, `-0.0` counts as smaller than `0.0`, so `Math.Max(-0.0, 0.0)`
is `0.0`.

### Rounding

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Floor` | `static Floor(x: Float) Float` | the largest whole number not above `x`: `Math.Floor(-2.5)` is `-3.0` |
| `Ceiling` | `static Ceiling(x: Float) Float` | the smallest whole number not below `x`: `Math.Ceiling(2.1)` is `3.0` |
| `Truncate` | `static Truncate(x: Float) Float` | `x` without its fraction, toward zero: `Math.Truncate(-2.7)` is `-2.0` |
| `Round` | `static Round(x: Float) Float` | the nearest whole number; half way rounds away from zero, as `x.Round(0)` does ([chapter 13](13-the-bazzulto-namespace.md#numbers)) |

They give a Float, because a Float can hold whole numbers far outside the
Int range. `ToInt()` turns the result into an Int.

.NET's `Math.Round` rounds half way to the even neighbor. Bazz rounds it
away from zero, everywhere, so `Math.Round(2.5)` is `3.0`, the answer you
learned at school.

### Powers, roots and logarithms

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Pow` | `static Pow(x: Float, y: Float) Float` | `x` to the power `y` |
| `Pow` | `static Pow(x: Int, y: Int) Int` | `x` multiplied by itself `y` times, `1` when `y` is `0`; throws an `ArgumentError` when `y` is negative, and an `OverflowError` when the result does not fit |
| `Sqrt` | `static Sqrt(x: Float) Float` | the square root; `NaN` for a negative number |
| `Exp` | `static Exp(x: Float) Float` | e to the power `x` |
| `Log` | `static Log(x: Float) Float` | the natural logarithm; `-Infinity` for `0`, `NaN` for a negative number |
| `Log10` | `static Log10(x: Float) Float` | the logarithm in base 10 |
| `Log2` | `static Log2(x: Float) Float` | the logarithm in base 2 |

### Angles

Angles are in radians: a whole turn is `2 * Math.PI`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Sin`, `Cos`, `Tan` | `static Sin(x: Float) Float`, and the same for the others | the sine, cosine and tangent of `x` |
| `Asin`, `Acos` | `static Asin(x: Float) Float`, `static Acos(x: Float) Float` | the angle whose sine, or cosine, is `x`; `NaN` outside `-1` to `1` |
| `Atan` | `static Atan(x: Float) Float` | the angle whose tangent is `x`, from `-PI / 2` to `PI / 2` |
| `Atan2` | `static Atan2(y: Float, x: Float) Float` | the angle of the point `(x, y)`, from `-PI` to `PI`, so it knows the quadrant |

### How exact the results are

A Float holds about 16 digits, so most results are rounded. Two promises
hold:

- `Abs`, `Sign`, `Min`, `Max`, `Clamp`, `Floor`, `Ceiling`, `Truncate`,
  `Round` and `Sqrt` give the exact answer, rounded once to the nearest
  Float, as IEEE 754 defines them. They give the same bits on every
  machine.
- The others, `Pow` of Floats, `Exp`, the logarithms and the angles, are
  within one unit in the last place of the exact answer. Two machines may
  differ in that last bit.

Why not the same bits everywhere for all of them? Getting every bit right
for `Sin` or `Pow` takes a much slower algorithm than the one each system
already has, and a learner never sees the difference in the 16th digit.

## Random

```bazz
var coin = new Random()
if coin.Next(2) == 0 {
  Console.WriteLine("heads")
} else {
  Console.WriteLine("tails")
}
```

A **random number generator** gives numbers that look like chance: you
cannot tell the next one from the ones before. A computer cannot roll a
die, so it computes them: it keeps a hidden state, and each number mixes
that state and moves it on. The first state comes from the **seed**, a
number you give or the system picks.

### Seeds and determinism

The same seed always gives the same numbers, in the same order, on every
machine and in every version of Bazz:

```bazz
var a = new Random(7)
var b = new Random(7)
Console.WriteLine(a.Next(100) == b.Next(100))   // true, always
```

That is what a seed is for. A test, a game level or a simulation that
uses `new Random(seed)` does exactly the same on every run, so you can
check its output, or replay a bug. Like an error message
([chapter 10](10-exceptions.md#the-messages)), the sequence of a seed is a
promise: a later Bazz never changes it.

`new Random()`, with no seed, takes a seed from the system, different on
each run. Use it when the program should behave differently each time,
and you do not need to repeat a run.

Each `Random` keeps its own state. Two generators never share it, so the
numbers one gives do not depend on what another one gave.

A `Random` is not for secrets: someone who sees enough of its numbers can
work out the rest. Passwords and keys need a cryptographic generator,
which comes later ([chapter 12](12-roadmap.md#more-of-the-library)).

### Members

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Random()` | a generator seeded by the system |
| constructor | `new Random(seed: Int)` | a generator seeded with `seed`; any Int is a seed |
| `Next` | `Next() Int` | an Int from `0` to the largest Int, each as likely |
| `Next` | `Next(max: Int) Int` | an Int from `0` up to, not including, `max`; `0` when `max` is `0`; throws an `ArgumentError` when `max` is negative |
| `Next` | `Next(min: Int, max: Int) Int` | an Int from `min` up to, not including, `max`, as a Range `min..max` holds; `min` when they are equal; throws an `ArgumentError` when `min` is greater than `max` |
| `NextFloat` | `NextFloat() Float` | a Float from `0.0` up to, not including, `1.0` |

`Next(1, 7)` is a die: `1` to `6`. The upper bound is left out, as in a
Range, so `Next(list.Length)` is always a position of the list.

### The algorithm

This section is for whoever implements `Random`, or wants to check it.
Every number is computed from 64-bit words, with arithmetic that wraps
around at 2⁶⁴, `^` for exclusive or, `<<` and `>>` for shifts, and
`rotl(x, k)` for `(x << k) | (x >> (64 - k))`.

1. **Seeding** uses SplitMix64. Take the seed's 64 bits, as a UInt64,
   as `z`. Four times, make one word of the state:
   `z = z + 0x9E3779B97F4A7C15`, then `x = z`,
   `x = (x ^ (x >> 30)) * 0xBF58476D1CE4E5B9`,
   `x = (x ^ (x >> 27)) * 0x94D049BB133111EB`, and the word is
   `x ^ (x >> 31)`. The four words, in order, are `s0`, `s1`, `s2`, `s3`.
2. **A draw** uses xoshiro256\*\* (Blackman and Vigna, 2018). The word it
   gives is `rotl(s1 * 5, 7) * 9`. Then the state moves on:
   `t = s1 << 17`, `s2 ^= s0`, `s3 ^= s1`, `s1 ^= s2`, `s0 ^= s3`,
   `s2 ^= t`, `s3 = rotl(s3, 45)`.
3. **`Next()`** is one draw shifted right by one bit, so it fits an Int
   and is never negative.
4. **`Next(min, max)`** computes `n = max - min` as a UInt64. When `n` is
   `0`, it gives `min` and draws nothing. Otherwise it draws until the
   word `x` is below `2⁶⁴ - (2⁶⁴ mod n)`, and gives `min + (x mod n)`.
   Throwing away the few words at the top keeps every result equally
   likely. `Next(max)` is `Next(0, max)`.
5. **`NextFloat()`** is one draw shifted right by 11 bits, times `2⁻⁵³`:
   one of the 2⁵³ Floats `0`, `2⁻⁵³`, ... below `1.0`, each as likely.

With the seed `42`, the first three `Next()` are `773499382201279371`,
`3495475846482271551` and `6272293381124279504`; ten `Next(1, 7)` are
`1, 1, 6, 6, 5, 1, 5, 4, 5, 6`; and two `NextFloat()` are
`0.08386297105988216` and `0.3789802506626686`.

Why these two algorithms? xoshiro256\*\* is small, fast, and passes the
statistical tests that matter, and SplitMix64 spreads any seed, even `0`
or `1`, over the whole state. .NET's own algorithm has changed between
versions, which is exactly what a seed must never do.

## What can fail

The failures here are mistakes in the arguments, which a correct program
avoids: they are not marked `throws`, and need no `try`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

| Member | Class | Message |
|--------|-------|---------|
| `Math.Abs` of the smallest Int | `OverflowError` | `the result does not fit in an Int` |
| `Math.Pow` of Ints, too large | `OverflowError` | `the result does not fit in an Int` |
| `Math.Pow` of Ints, a negative exponent | `ArgumentError` | `the exponent <y> is negative` |
| `Math.Sign` of `NaN` | `ArgumentError` | `NaN has no sign` |
| `Math.Clamp`, `Random.Next(min, max)`, with `min` above `max` | `ArgumentError` | `the minimum <min> is greater than the maximum <max>` |
| `Random.Next(max)` with a negative `max` | `ArgumentError` | `the maximum <max> is negative` |
