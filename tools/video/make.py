#!/usr/bin/env python3
"""Assemble the film.

    python3 make.py es timings   # synthesise the narration, write timings_es.json
    node record.mjs URL frames_es es --timings timings_es.json
    python3 make.py es video     # cut the footage to the narration and join everything

Needs piper (with the voices in ./voices), ffmpeg and node with puppeteer-core.
"""
import json, os, subprocess as sp, sys, wave

lang, mode = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "video")
S = os.path.dirname(os.path.abspath(__file__))
OUT = f"{S}/build_{lang}"
os.makedirs(OUT, exist_ok=True)
VOICE = {"es": "es_ES-davefx-medium", "en": "en_US-ryan-high"}[lang]
FPS = 25

# (scene, kind, [(subtitle, spoken or None)])
ES = [
 ("title", "slide", [
  ("Diseñar la red de fibra óptica de un municipio le lleva a un ingeniero varios días.", None),
  ("Este programa hace un primer diseño completo en 50 milisegundos.", "Este programa hace un primer diseño completo en cincuenta milisegundos."),
 ]),
 ("build", "footage", [
  ("Escribes el nombre. Él descarga las calles y los edificios de OpenStreetMap, estima cuántos hogares hay y elige dónde poner la central.",
   "Escribes el nombre. Él descarga las calles y los edificios de open estrit map, estima cuántos hogares hay, y elige dónde poner la central."),
  ("Desde ahí teje la red. En dorado, la alimentación. En azul, la distribución. Cada punto es un hogar.", None),
  ("Elige las calles más baratas para llegar a todos, coloca armarios y cajas, y dimensiona cada cable.", None),
 ]),
 ("physics", "slide", [
  ("Pero una red de fibra hasta el hogar no lleva amplificadores.", None),
  ("La luz sale de la central, se reparte en cada divisor, se atenúa en cada kilómetro, y tiene que llegar con potencia suficiente para que el receptor la lea.", None),
 ]),
 ("light", "footage", [
  ("Por eso calcula la potencia que recibe cada hogar, uno por uno.", None),
  ("Haz clic en cualquiera y verás el camino de su luz, y cada decibelio que pierde.", None),
  ("Conectores, fibra, divisores, empalmes: todo sumado y comparado con el límite del receptor.", None),
 ]),
 ("drag", "footage", [
  ("Y como tarda milisegundos, el diseño deja de ser un documento.", None),
  ("Arrastra la central, y toda la red se rediseña bajo el cursor: 40 veces por segundo.", "Arrastra la central, y toda la red se rediseña bajo el cursor: cuarenta veces por segundo."),
 ]),
 ("split", "footage", [
  ("¿Y si repartes la luz entre más hogares? Con dos divisores de 1 a 16, la señal se divide entre 256 y el pueblo entero se queda a oscuras.",
   "¿Y si repartes la luz entre más hogares? Con dos divisores de uno a dieciséis, la señal se divide entre doscientos cincuenta y seis, y el pueblo entero se queda a oscuras."),
  ("Cambia a una óptica más potente, y vuelve.", None),
 ]),
 ("cut", "footage", [
  ("También responde a la pregunta de las tres de la mañana: si se corta este cable, ¿quién se queda sin servicio?", None),
  ("{CUT_ES}", "{CUT_ES_SPOKEN}"),
 ]),
 ("search", "footage", [
  ("Funciona con cualquier municipio que esté en OpenStreetMap. Esto es Palmanova, en Italia.", "Funciona con cualquier municipio que esté en open estrit map. Esto es Palmanova, en Italia."),
  ("Y todo ocurre en tu navegador. El motor está escrito en Rust y compilado a WebAssembly. No hay ningún servidor.",
   "Y todo ocurre en tu navegador. El motor está escrito en Rast, y compilado a güeb asémbli. No hay ningún servidor."),
 ]),
 ("limits", "slide", [
  ("Es un primer borrador, no un proyecto constructivo. No sabe qué canalizaciones existen ya, y el número de hogares es una estimación.", None),
  ("Pero convierte días de trabajo en un punto de partida instantáneo.", None),
 ]),
 ("cta", "slide", [
  ("Es código abierto. Pruébalo en tu navegador, o en la terminal.", None),
  ("El enlace está en la descripción.", None),
 ]),
]
EN = [
 ("title", "slide", [
  ("Designing the fibre network of a town takes an engineer several days.", None),
  ("This program produces a complete first design in 50 milliseconds.", "This program produces a complete first design in fifty milliseconds."),
 ]),
 ("build", "footage", [
  ("You type the name. It downloads the streets and buildings from OpenStreetMap, estimates how many homes there are, and picks a spot for the central office.",
   "You type the name. It downloads the streets and buildings from Open Street Map, estimates how many homes there are, and picks a spot for the central office."),
  ("From there it weaves the network. Gold is the feeder. Blue is the distribution. Every dot is a home.", None),
  ("It picks the cheapest streets that reach everyone, places cabinets and boxes, and sizes every cable.", None),
 ]),
 ("physics", "slide", [
  ("But a fibre-to-the-home network has no amplifiers.", "But a fibre to the home network has no amplifiers."),
  ("Light leaves the central office, is divided at every splitter, fades with every kilometre, and must still arrive strong enough for the receiver to read it.", None),
 ]),
 ("light", "footage", [
  ("So it works out the power every home receives, one by one.", None),
  ("Click any of them and you see the path of its light, and every decibel it loses.", None),
  ("Connectors, fibre, splitters, splices: all added up and compared with the receiver's limit.", None),
 ]),
 ("drag", "footage", [
  ("And because it takes milliseconds, the design stops being a document.", None),
  ("Drag the central office, and the whole network redesigns under your cursor: 40 times a second.", "Drag the central office, and the whole network redesigns under your cursor: forty times a second."),
 ]),
 ("split", "footage", [
  ("What if you share the light among more homes? With two 1-to-16 splitters the signal is divided by 256, and the whole town goes dark.",
   "What if you share the light among more homes? With two one to sixteen splitters, the signal is divided by two hundred and fifty six, and the whole town goes dark."),
  ("Switch to stronger optics, and it comes back.", None),
 ]),
 ("cut", "footage", [
  ("It also answers the three-in-the-morning question: if this cable is cut, who loses service?", "It also answers the three in the morning question: if this cable is cut, who loses service?"),
  ("{CUT_EN}", "{CUT_EN_SPOKEN}"),
 ]),
 ("search", "footage", [
  ("It works with any town that is on OpenStreetMap. This is Palmanova, in Italy.", "It works with any town that is on Open Street Map. This is Palmanova, in Italy."),
  ("And it all happens in your browser. The engine is written in Rust and compiled to WebAssembly. There is no server.",
   "And it all happens in your browser. The engine is written in Rust, and compiled to Web Assembly. There is no server."),
 ]),
 ("limits", "slide", [
  ("It is a first draft, not a construction project. It does not know which ducts already exist, and the number of homes is an estimate.", None),
  ("But it turns days of work into an instant starting point.", None),
 ]),
 ("cta", "slide", [
  ("It is open source. Try it in your browser, or in your terminal.", None),
  ("The link is in the description.", None),
 ]),
]
# The number of homes the big cut leaves dark is read off the design, never typed by hand.
facts = json.load(open(f"{S}/facts.json")) if os.path.exists(f"{S}/facts.json") else {}
def fill(t):
    for k, v in facts.items():
        t = t.replace("{" + k + "}", v)
    return t
SCENES = [(sid, kind, [(fill(a), fill(b) if b else None) for a, b in lines]) for sid, kind, lines in {"es": ES, "en": EN}[lang]]
run = lambda *a, **k: sp.run(a, check=True, stdout=sp.DEVNULL, stderr=sp.PIPE, **k)

def wav_len(p):
    with wave.open(p) as w: return w.getnframes() / w.getframerate()

def tts(text, out):
    stamp = out + ".txt"
    if os.path.exists(out) and os.path.exists(stamp) and open(stamp).read() == text: return
    sp.run([os.path.expanduser("~/.local/bin/piper"), "-m", f"{S}/voices/{VOICE}.onnx", "-f", out, "--length-scale", "1.04"],
           input=text.encode(), check=True, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    open(stamp, "w").write(text)

def chunks(text, limit=58):
    words, out, cur = text.split(), [], ""
    for w in words:
        if cur and len(cur) + 1 + len(w) > limit: out.append(cur); cur = w
        else: cur = (cur + " " + w).strip()
    if cur: out.append(cur)
    if len(out) > 1 and len(out[-1]) < 14:
        last = out.pop(); out[-1] += " " + last
    return out

LEAD, GAP, TAIL = 0.5, 0.38, 0.9
# breathing room after the narration, so the pictures can finish what they are doing
EXTRA = {"build": 1.2, "light": 1.6, "drag": 3.2, "split": 2.6, "cut": 2.6, "search": 4.6}
plan = []
for sid, kind, lines in SCENES:
    t, starts, wavs = LEAD, [], []
    for i, (sub, spoken) in enumerate(lines):
        w = f"{OUT}/{sid}_{i}.wav"; tts(spoken or sub, w); d = wav_len(w)
        starts.append(round(t, 2)); wavs.append((w, t, d, sub)); t += d + GAP
    dur = round((t - GAP + TAIL + EXTRA.get(sid, 0)) * FPS) / FPS
    plan.append((sid, kind, wavs, dur, starts))
if mode == "timings":
    json.dump({sid: {"dur": dur, "lines": starts} for sid, kind, _, dur, starts in plan if kind == "footage"}, open(f"{S}/timings_{lang}.json", "w"), indent=1)
    for sid, kind, _, dur, starts in plan: print(f"{sid:8} {kind:8} {dur:5.1f} s  lines at {starts}")
    print("total", round(sum(p[3] for p in plan), 1), "s")
    sys.exit()

ts = lambda t: f"{int(t // 3600)}:{int(t % 3600 // 60):02d}:{t % 60:05.2f}"
parts, srt, clock, chapters = [], [], 0.0, []
for sid, kind, wavs, dur, starts in plan:
    chapters.append((sid, clock))
    flt = "".join(f"[{i}:a]adelay={int(st * 1000)}:all=1[a{i}];" for i, (_, st, _, _) in enumerate(wavs))
    flt += "".join(f"[a{i}]" for i in range(len(wavs))) + f"amix=inputs={len(wavs)}:normalize=0,apad=whole_dur={dur},aresample=48000,pan=stereo|c0=c0|c1=c0[a]"
    cmd = ["ffmpeg", "-y", "-loglevel", "error"]
    for w, *_ in wavs: cmd += ["-i", w]
    run(*cmd, "-filter_complex", flt, "-map", "[a]", "-t", f"{dur}", f"{OUT}/{sid}.wav")
    cues = []
    for w, st, d, sub in wavs:
        cs = chunks(sub); total = sum(len(c) for c in cs); a = st
        for c in cs:
            b = a + d * len(c) / total; cues.append((a, b, c)); a = b
    ml, mr = (372, 30) if kind == "footage" else (140, 140)
    ass = f"""[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080
WrapStyle: 0

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: S,Noto Sans,46,&H00FFFFFF,&H00FFFFFF,&H000F0805,&HA00F0805,1,0,0,0,100,100,0,0,3,10,0,2,{ml},{mr},58,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
    for a, b, c in cues:
        ass += f"Dialogue: 0,{ts(a)},{ts(b)},S,,0,0,0,,{c}\n"
        srt.append((clock + a, clock + b, c))
    open(f"{OUT}/{sid}.ass", "w").write(ass)
    fade = f"fade=t=in:st=0:d=0.3,fade=t=out:st={dur - 0.3:.2f}:d=0.3"
    sub = f"subtitles={OUT}/{sid}.ass"
    if kind == "slide":
        png = f"{OUT}/{sid}.png"
        run("node", f"{S}/slide.mjs", f"{S}/slides.html", sid, lang, png)
        nf = int(dur * FPS)
        vf = f"scale=3840:2160:flags=lanczos,zoompan=z='1+0.03*on/{nf}':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={nf}:s=1920x1080:fps={FPS},{sub},{fade},format=yuv420p"
        vin = ["-i", png]
    else:
        frames = f"{S}/frames_{lang}/{sid}"
        have = len(os.listdir(frames)) / FPS
        if have + 0.05 < dur: print(f"  note: {sid} footage is {have:.1f} s, narration needs {dur:.1f} s (last frame held)")
        vf = f"tpad=stop_mode=clone:stop_duration={dur},{sub},{fade},format=yuv420p"
        vin = ["-framerate", str(FPS), "-i", f"{frames}/f%05d.jpg"]
    run("ffmpeg", "-y", "-loglevel", "error", *vin, "-i", f"{OUT}/{sid}.wav", "-vf", vf, "-t", f"{dur}", "-r", str(FPS),
        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-c:a", "aac", "-b:a", "160k", "-shortest", f"{OUT}/{sid}.mp4")
    parts.append(f"{OUT}/{sid}.mp4"); clock += dur
    print(f"{sid}: {dur:.1f} s", flush=True)

open(f"{OUT}/list.txt", "w").write("".join(f"file '{p}'\n" for p in parts))
os.makedirs(f"{S}/../../out", exist_ok=True)
final = os.path.abspath(f"{S}/../../out/fiberweave_{lang}.mp4")
run("ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", f"{OUT}/list.txt", "-c", "copy", "-movflags", "+faststart", final)
st = lambda t: f"{int(t // 3600):02d}:{int(t % 3600 // 60):02d}:{int(t % 60):02d},{int(t * 1000 % 1000):03d}"
open(final[:-4] + ".srt", "w").write("".join(f"{i + 1}\n{st(a)} --> {st(b)}\n{c}\n\n" for i, (a, b, c) in enumerate(srt)))
json.dump([{"scene": s, "at": round(t, 1)} for s, t in chapters], open(final[:-4] + ".chapters.json", "w"))
print("total", f"{clock:.1f} s ->", final)
