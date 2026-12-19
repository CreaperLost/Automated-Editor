# Gaming research data

Data for the [Research tab](../research-tab.md) (TRK). The feature doc owns the design, the
channel list with notes, the first read and the questions; this folder holds the files.

| File | What |
|---|---|
| [channels.json](channels.json) | The GTA 6 profile: 17 channels and George's own (The Aero, tagged mine), ids, what each makes. TRK-1 seeds the app's profile from it |
| [snapshots/](snapshots/) | One file per run: each channel's latest 15 uploads with views |
| [gaming_research.py](../../scripts/gaming_research.py) | Takes a snapshot and prints the uploads that beat their channel's usual views. Goes when TRK-1 lands |

```bash
python scripts/gaming_research.py            # last 14 days
python scripts/gaming_research.py --days 21 --top 20
```
