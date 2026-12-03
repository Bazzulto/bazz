---
title: "IShape"
description: "A shape you can measure."
sidebar:
  label: "IShape"
---

A shape you can measure.

```bazz
public interface IShape
```

## Remarks

Every shape knows its own area, so code that adds areas up
works for shapes it has never heard of.

## Properties

### Label

```bazz
Label: String { get; }
```

A name to show, such as `"circle"`.

**Type:** String

## Methods

### Area()

```bazz
function Area() Float
```

The area of the shape, in square units.

**Returns:** Float: the area; never negative
