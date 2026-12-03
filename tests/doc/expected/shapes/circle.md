---
title: "Circle"
description: "A circle, given by its radius."
sidebar:
  label: "Circle"
---

A circle, given by its radius.

```bazz
public class Circle : IShape
```

**Bases:** [IShape](./ishape.md)

## Example

```bazz
import Shapes

var unit = new Circle(1.0)
Console.WriteLine(unit.Area())
```

## Constructors

### new(radius)

```bazz
public new(radius: Float)
```

Makes a circle.

| Parameter | Type | Description |
|-----------|------|-------------|
| `radius` | Float | the distance from the center to the edge |

**Throws:**

- `ArgumentError`: never; kept to show the section

## Fields

### PI_ISH

```bazz
public static readonly PI_ISH: Float
```

Close enough to pi for a sample.

## Properties

### Label

```bazz
public Label: String { get; }
```

Always `"circle"`.

**Type:** String

## Methods

### Area()

```bazz
public function Area() Float
```

The area: pi times the radius squared.

**Deprecated since 1.2:** use `Scale` instead

**Returns:** Float: the area

### Scaled(factor)

```bazz
public function Scaled(factor: Float) Circle
```

Scales the circle.

| Parameter | Type | Description |
|-----------|------|-------------|
| `factor` | Float | how many times larger |

**Returns:** [Circle](./circle.md): a new circle
