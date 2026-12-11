"""Rebuild the cost chart from the PTY results."""
from pathlib import Path
import json

root = Path(__file__).parent
d = json.loads((root / "fedora.json").read_text())
svg = ['''<svg xmlns="http://www.w3.org/2000/svg" width="1040" height="284" viewBox="0 0 1040 284" role="img" aria-label="CPU and memory use on Fedora">
<rect width="1040" height="284" fill="#0b121e" rx="8"/>
<g fill="#e1edfc" font-family="monospace" font-size="18">
<text x="30" y="46" fill="#8299b6">PTY / 110×28</text>
<text x="216" y="46">CPU · % of one core</text>
<text x="630" y="46">Resident memory · MiB</text>''']
for i, key in enumerate(("overview", "processes", "eco", "paused")):
    y = 93 + 48*i
    cpu = d[key]["cpu_pct"]
    rss = d[key]["rss_kib"]/1024
    svg.append(f'''<text x="30" y="{y}">{key.upper()}</text>
<path d="M216 {y-6}h{cpu*1300:.2f}" stroke="#54e4c5" stroke-width="13"/>
<text x="480" y="{y}">{cpu:.4f}%</text>
<path d="M630 {y-6}h{rss*72:.2f}" stroke="#ff9963" stroke-width="13"/>
<text x="922" y="{y}">{rss:.2f}</text>''')
svg.append("</g></svg>")
(root.parent / "assets/cost.svg").write_text("\n".join(svg)+"\n")
