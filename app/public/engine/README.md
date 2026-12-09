# Bundled Stockfish

`stockfish-19-lite-single.js` and `stockfish-19-lite-single.wasm` are the
**lite, single-threaded** Stockfish.js 19 build, taken unmodified from the
[`stockfish` npm package](https://www.npmjs.com/package/stockfish) 19.0.1
(`bin/stockfish-19-lite-single.*`), which is built from
[nmrugg/stockfish.js](https://github.com/nmrugg/stockfish.js) v19.0.1.

- Engine: Stockfish 19, small NNUE net ("lite")
- Size: 28 KB JS + 1.8 MB WASM
- Single-threaded: no `SharedArrayBuffer`, so no COOP/COEP headers are needed
- Licence: GPL-3.0 (the app is GPL-3.0-or-later); see `COPYING.txt`

SHA-256 of the files as bundled:

```
CCB130D7FF29408531C47D859A49F91D59D4F482D05A53EB1A3231A4F624C91A  stockfish-19-lite-single.js
EE4F115BDB2D32CADF96CADA104A05B5EC257D7AD6F57582190B49BC71F096DE  stockfish-19-lite-single.wasm
```

The pair must stay together: the JS locates the WASM next to itself, and it is
served with `application/wasm`. The app's CSP allows WASM compilation with
`script-src 'self' 'wasm-unsafe-eval'`; dropping that directive makes the engine
fail with `CompileError: ... violates the following Content Security policy`.

To upgrade:

```powershell
$base = 'https://unpkg.com/stockfish@<version>'
Invoke-WebRequest "$base/bin/stockfish-19-lite-single.js" -OutFile stockfish-19-lite-single.js
Invoke-WebRequest "$base/bin/stockfish-19-lite-single.wasm" -OutFile stockfish-19-lite-single.wasm
Invoke-WebRequest "$base/Copying.txt" -OutFile COPYING.txt
```

Then update the hashes above and re-run the engine check in `docs/ENGINE.md`.
