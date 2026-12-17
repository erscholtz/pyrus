# pyrus

A small typesetting language and compiler written in Rust, built around how I like to write documents. The goal was a fast way to produce documents without the setup overhead of LaTeX.

It is no longer being actively developed. I have moved back over to Typst. The reason being that the more that I work on pyrus the more scripting like Typst, which in turn just rebuilding the things that Typst already does well. I might come back and rethink some of my ideas at some point.

## Quick Start

### Building

```bash
cargo build --release
```

### Running

```bash
cargo run -- resume.ink

# or run the release binary directly
./target/release/pyrus resume.ink
```

### Testing

```bash
cargo test
```

## Dependencies

| Package  | Version | Purpose             |
|----------|---------|---------------------|
| krilla   | 0.9.1   | PDF generation      |
| harfrust | 0.8.2   | Font glyph handling |

## Status

Pyrus is complete end to end and can still be used to produce documents. It is archived as it stands.

- [x] Lexer
- [x] Parser
- [x] HIR (high-level IR)
- [x] layout engine
- [x] PDF rendering backend

## What Was Planned

These were on the roadmap when development stopped. The first one, full scripting, is the main reason I moved back to Typst.

- [ ] Turing-complete scripting
- [ ] Default styles and settings
- [ ] Math and formula support
- [ ] `--watch` and incremental compilation
- [ ] Multi-file projects
- [ ] Embedding Pyrus as a library in other projects

## Example

`resume.ink` is a full sample document:

```bash
cargo run -- resume.ink
```

## License

See [LICENSE](LICENSE).
