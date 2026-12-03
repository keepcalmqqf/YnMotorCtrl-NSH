# Screen captures

These PNGs are drawn and saved by NSH itself, not by a screen recorder.

```sh
nsh test Screenshots.test.tsx --target macos --display 1
```

`Screenshots.test.tsx` opens the app at `1240 × 820`, walks through the pages,
and writes both light and dark captures here. A headless `nsh test` run skips
the capture because only a real platform draws the app.
