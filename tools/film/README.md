# The showcase on the home page

A 30 second film from Earth at night to the Northstar, which opens into the launcher. `tools\film.ps1` makes everything in `website\film\` except `captions.vtt`, which is written by hand.

- `film.js` is the whole film: the land, Earth and its air, the clouds, the stars, the avatar and its skin, the camera, and every note and noise. It uses WebGL 2 and Web Audio, no library, and no outside pictures, models or recordings. The story and its times stand at the top, in seconds.
- `film.py` opens it in a browser without a window and turns the pictures into a video file.
- The last two seconds show the real library page. The launcher draws it itself in the test `picture_for_the_film`, with example profiles. Nothing on it is retouched. The film opens it out of a star and adds round corners, a thin edge and a glow.
- The name and the download button beside it are part of the web page, not of the video. That way the button works, and `tools\site.ps1` can change it.

## Change the film

1. Edit `film.js`. Look at single moments with `python tools\film\film.py stills OUT 5,13.2 --size 960x540`. `--bare` leaves out the avatar and the launcher.
2. Run `.\tools\film.ps1` (about four minutes, 4 GB for a while). If the launcher looks different now, this also takes a new picture of it.
3. If something happens at another time, change `website\film\captions.vtt`, the text `story` in `website\index.html`, and `OPENS_AT` and `NAME_AT` in `website\film.js`. `OPENS_AT` is the moment before the last star opens, `NAME_AT` the moment when the launcher has settled on the right.

## Use another video instead

Keep the file names, and nothing else has to change:

| File in `website\film\` | What it is |
| --- | --- |
| `northstar.webm`, `northstar.mp4` | 1920 × 1080, AV1 with Opus and H.264 with AAC. The browser takes the first one it can play. |
| `northstar-phone.webm`, `northstar-phone.mp4` | 1280 × 720, for windows up to 1040 pixels wide |
| `poster.webp` | First picture, before the film starts |
| `sky.webp` | The still sky for people who asked for less motion |
| `end.webp`, `end-phone.webp` | Last picture. On the wide one, the left 37 % stay free for the name and the button. |
| `captions.vtt` | Captions |

If the codecs differ, change `type` in the `<source>` lines of `website\index.html`. If the new film has another length or ending, adjust the two times from step 3.