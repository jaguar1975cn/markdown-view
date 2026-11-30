# Markdown Viewer Sample

A paragraph with **bold**, *italic*, ~~strikethrough~~, `inline code`, and a [link to GitHub](https://github.com).
Autolinks are supported too: <https://www.rust-lang.org>.

> [!NOTE]
> This is a GitHub-style alert.

> [!WARNING]
> Be careful with this one.

> A normal blockquote
> spanning lines.

## Contents
- [Tables](#tables)
- [Images](#images)
- [Mermaid](#mermaid-diagrams)
- [Another file](other.md)

## Lists

1. First
2. Second
   - nested *bullet*
   - another
3. Third

- [x] Task done
- [ ] Task pending

Term
: Definition list entry

## Tables

| Feature | Status | Notes |
|:--------|:------:|------:|
| Text | ✅ | right-aligned |
| Tables | ✅ | with **inline** `markup` |
| Mermaid | ✅ | click to zoom |

## Images

Local PNG (relative path):

![gradient](img/gradient.png)

Local SVG via raw HTML: <img src="img/logo.svg" width="60" alt="logo">

Missing image: ![missing](img/nope.png)

## Code

```rust
fn main() {
    let greeting = "Hello, world!";
    println!("{greeting}");
}
```

```python
def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)
```

## Mermaid diagrams

```mermaid
flowchart LR
    A[Open file] --> B{Is Markdown?}
    B -- yes --> C[Render with pulldown-cmark]
    B -- no --> D[Open with system app]
    C --> E[Mermaid / highlight.js]
    E --> F((Display))
```

```mermaid
sequenceDiagram
    participant U as User
    participant V as Viewer
    participant FS as File system
    U->>V: open README.md
    V->>FS: read file
    FS-->>V: contents
    V-->>U: rendered HTML
    FS--)V: file changed
    V-->>U: live reload
```

```mermaid
pie title Languages
    "Rust" : 60
    "JavaScript" : 30
    "CSS" : 10
```

Footnote reference[^1].

---

<details><summary>Raw HTML details</summary>

Hidden content with <kbd>Ctrl</kbd>+<kbd>O</kbd>.

</details>

[^1]: The footnote text.
