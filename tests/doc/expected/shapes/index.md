---
title: "Shapes"
description: "The types, functions and constants of the namespace Shapes."
sidebar:
  label: "Shapes"
---

## Classes

| Type | Summary |
|------|---------|
| [Circle](./circle.md) | A circle, given by its radius. |

## Interfaces

| Type | Summary |
|------|---------|
| [IShape](./ishape.md) | A shape you can measure. |

## Enums

| Type | Summary |
|------|---------|
| [Side](./side.md) | The sides a shape can be drawn on. |

## Functions

### TotalArea(shapes)

```bazz
public function TotalArea(shapes: List<IShape>) Float
```

Adds up the areas of some shapes.

| Parameter | Type | Description |
|-----------|------|-------------|
| `shapes` | List&lt;[IShape](./ishape.md)&gt; | the shapes; may be empty |

**Returns:** Float: the total area, `0.0` for none
