# Ragnarok audio delivery

The 24-hero delivery includes Lu Bu v3, Thor v2 and the remaining 22 remasters.
Use the complete delivery for a fresh checkout. Running an older individual hero
seeder afterwards can overwrite the new mixes. MP3s and production WAVs stay
outside Git, like the individual hero deliveries.

```sh
python -I tools/kit/seed_ragnarok_audio.py --check
python -I tools/kit/seed_ragnarok_audio.py --from Ragnarok-24-MP3.zip --verify-only
python -I tools/kit/seed_ragnarok_audio.py --from Ragnarok-24-MP3.zip
```

The default is `outputs/ragnarok_audio_rework/Ragnarok-24-MP3.zip` under
`TFM2_GAME_DIR`. The ZIP layout is `ragnarok/sound/bgm/<clip>.mp3`. A flat
MP3 directory works too. The importer verifies all 439 SHA-256 values before
writing into the ignored `ragnarok/sound/sfx` staging directory. Package with
the usual `tools/package_mod.py` workflow. It selects the 436 bound clips.
Jack's glint and Zerofuku's ground and ground_hit remain available as spares.
CI checks the event references and manifest without requiring the audio files.

## Rebuild the 23 new mixes

```sh
python tools/kit/ragnarok_audio/render.py path/to/ragnarok_audio_rework empty-output-directory
```

Tested on Windows with numpy 2.4.4, scipy 1.18.1, soundfile 0.14.0 and
imageio-ffmpeg 0.6.0. The final byte check is encoder dependent.
Use the prepared production WAVs at 44.1 kHz mono. No previous MP3s are required.

- `src/thor/` holds trimmed Foley by sample name, thunder by numeric ID and
  the Kim_Vocal_2 and UVR-MDX-NET-Voc_FT isolated vocal tracks. See
  `thor.json` for sources. Render Thor's 14 effects in order for seeded room
  tails, then blend and master four lines. Six other lines are unchanged.
- `src/` contains the prepared Foley WAVs by alias from `foley.json`.
  Each `score.txt` section sets a hero and reflection level. The first token
  on each row names the effect. Layers use
  `sample:rate%:gain%:delay_ms:lowpass_Hz:highpass_Hz`, with defaults of
  100, 100, 0, 14500 and 53. A tilde reverses a sample. The generated low,
  pulse and veil layers use the rate field for frequency. Zap adds arcs.
  Cast and impact use separate clips with the original frame counts.
- `wav/` supplies the 120 finished 24-bit voice masters for these 22 heroes.
  The renderer encodes these directly. `voices.json` records the source,
  timing and mastering details, including the 50 lines with vocal separation.
  Kintoki and Susanoo have effects only.

The renderer checks each of the 413 outputs against `clips.tsv`. The other
26 files come from the complete delivery, including Lu Bu's 20 clips covered
by [his production notes](../../../assets/source/lubu/README.md).
