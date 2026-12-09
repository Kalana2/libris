# Libris web

The browser front end for Libris: React + TypeScript, built with Vite and
styled with Tailwind using the design tokens from the Figma v2 file. It talks
to the Rust API (`libris serve`) and contains no business rules.

## Develop

```bash
cargo run -- serve          # in the repo root: the API on http://127.0.0.1:3000
npm install                 # in web/, once
npm run dev                 # http://localhost:5173, /api is proxied to :3000
```

## Check

```bash
npm run check               # tsc + oxlint + vitest (also run by pre-commit)
npm run build               # production build into web/dist
```
