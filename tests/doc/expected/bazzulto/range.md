---
title: "Range"
description: "The Ints from Start up to, not including, End: what a..b makes."
sidebar:
  label: "Range"
---

The Ints from `Start` up to, not including, `End`: what `a..b` makes.

```bazz
public struct Range : IEnumerable<Int>
```

**Bases:** [IEnumerable](./ienumerable.md)&lt;[Int](./int.md)&gt;

## Remarks

Why not include `End`? Because then `0..list.Length` holds
every index of a list, and `End - Start` is how many numbers there
are. A Range whose `End` is not above its `Start` is empty.

## Example

```bazz
for i in 1..4 {
  Console.WriteLine(i)   // 1, then 2, then 3
}
```

## Properties

### Start

```bazz
public Start: Int { get; }
```

The first number of the range.

**Type:** [Int](./int.md)

#### Example

```bazz
Console.WriteLine((2..5).Start)   // 2
```

### End

```bazz
public End: Int { get; }
```

The number the range stops before: it is not part of the range.

**Type:** [Int](./int.md)

#### Example

```bazz
Console.WriteLine((2..5).End)   // 5
```

### Count

```bazz
public Count: Int { get; }
```

How many numbers the range holds: `End - Start`, or `0` when the
range is empty.

**Type:** [Int](./int.md)

#### Example

```bazz
Console.WriteLine((2..5).Count)   // 3
Console.WriteLine((5..2).Count)   // 0
```

## Methods

### Contains(n)

```bazz
public function Contains(n: Int) Bool
```

Whether a number is one of the numbers of the range.

| Parameter | Type | Description |
|-----------|------|-------------|
| `n` | [Int](./int.md) | the number to look for |

**Returns:** [Bool](./bool.md): `true` when `Start <= n` and `n < End`

#### Remarks

It compares with the two ends, so it takes the same time
for a range of three numbers and of three billion.

#### Example

```bazz
var workingHours = 9..17
Console.WriteLine(workingHours.Contains(12))   // true
Console.WriteLine(workingHours.Contains(17))   // false
```
