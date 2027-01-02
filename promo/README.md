# Peeko promo

A 27.5 second ad, 1920 x 1080, made with [HyperFrames](https://github.com/heygen-com/hyperframes). The finished video is `peeko-promo.mp4`.

- `index.html` puts the four scenes and the sound in order
- `compositions/` the scenes: `peek`, `type`, `pages`, `end`. The words on screen are in these files
- `thumbnail.html` the picture for the video on Facebook, saved as `thumbnail.png`
- `assets/peeko.js` Peeko's own drawing code (`src/draw.rs`, `src/ui.rs`) as SVG, with the same sizes, colors and font
- `assets/sound.py` makes `music.wav` and `sfx.wav`. Run it with `python assets/sound.py assets`

To change it you need Node 22.19 or newer and FFmpeg:

    npm run dev      (preview)
    npm run check    (look for mistakes)
    npm run render   (make the video)

The app icons are stand-ins, like the ones in the main README. The song and the files shown are made up.

The font is JetBrains Mono, under its own license in `../assets/JetBrainsMono-OFL.txt`.
