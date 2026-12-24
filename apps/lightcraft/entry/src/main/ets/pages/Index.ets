import lc from 'liblightcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  negative_gamma: number;
  range_stops: number;
  display_stops: number;
}

interface FilmPreset {
  name: string;
  tone: string;
  look: string;
  presat: number;
  contrast: number;
  temp: number;
  tint: number;
  saturation: number;
  monochrome: boolean;
  gamma: number[];
  base: number[];
}

interface Catalog {
  ok: boolean;
  presets: FilmPreset[];
  tones: string[];
  looks: string[];
  wb: string[];
}

interface FilmParams {
  exposure: number;
  brightness: number;
  contrast: number;
  temp: number;
  tint: number;
  saturation: number;
  tone: string;
  look: string;
  wb: string;
  monochrome: boolean;
  fade: number;
  glow: number;
  soft_highs: number;
  soft_lows: number;
  lights: number;
  darks: number;
  whites: number;
  blacks: number;
  range: number;
  presat: number;
  balance: number[];
}

interface AnalysisInfo {
  source: string;
  base: number[];
  black: number[];
  white: number[];
}

interface MeasResult {
  ok: boolean;
  error?: string;
  base?: number[];
  black?: number[];
  white?: number[];
  balance?: number[];
}

interface MeasurementInfo {
  border: number;
  neutral: boolean;
  result: MeasResult;
}

interface FilmStats {
  before_mean: number[];
  mean: number[];
  luma_mean: number;
  luma_std: number;
  clip_black: number;
  clip_white: number;
  hist: number[];
  error_vs_scene_255: number;
  bias_255: number[];
}

interface FilmRender {
  ok: boolean;
  error?: string;
  tag: string;
  preset: FilmPreset;
  params: FilmParams;
  analysis: AnalysisInfo;
  measurement: MeasurementInfo;
  width: number;
  height: number;
  preview_w: number;
  preview_h: number;
  before: string[];
  after: string[];
  stats: FilmStats;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State presetNames: string[] = [];
  @State presetIdx: number = 0;

  @State exposure: number = 0;
  @State adjBright: number = 0;
  @State adjContrast: number = 0;
  @State temp: number = 0;
  @State tint: number = 0;
  @State saturation: number = 0;
  @State fade: number = 0;
  @State glow: number = 0;
  @State whites: number = 0;
  @State blacks: number = 0;
  @State range: number = 3;
  @State presat: number = 3;

  @State neutral: boolean = true;
  @State useBaseOnly: boolean = false;
  @State monoMode: number = 0;
  @State toneOverride: string = '';
  @State lookOverride: string = '';
  @State wbOverride: string = '';

  @State tones: string[] = [];
  @State looks: string[] = [];
  @State wbs: string[] = [];
  @State toneIdx: number = 0;
  @State lookIdx: number = 0;
  @State wbIdx: number = 0;

  @State showAfter: boolean = true;
  @State before: string[] = [];
  @State after: string[] = [];
  @State hasResult: boolean = false;
  @State statLine: string = '';
  @State paramLine: string = '';
  @State measLine: string = '';
  @State presetLine: string = '';

  private pw: number = 36;
  private ph: number = 24;
  private canvasReady: boolean = false;
  private histReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private histSettings: RenderingContextSettings = new RenderingContextSettings(true);
  private histCtx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.histSettings);
  private hist: number[] = [];

  aboutToAppear(): void {
    try {
      const v = JSON.parse(lc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.join(', ')} · negative gamma ${v.negative_gamma}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(lc.catalog()) as Catalog;
      const names: string[] = [];
      for (let i = 0; i < c.presets.length; i++) {
        names.push(c.presets[i].name);
      }
      this.presetNames = names;
      this.tones = c.tones;
      this.looks = c.looks;
      this.wbs = c.wb;
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.render();
  }

  num(v: number): string {
    return v.toFixed(3);
  }

  argsJson(): string {
    let s = `{"preset":"${this.presetNames.length > 0 ? this.presetNames[this.presetIdx] : 'Standard'}",` +
      `"exposure":${this.num(this.exposure)},"brightness":${this.num(this.adjBright)},"contrast":${this.num(this.adjContrast)},` +
      `"temp":${this.num(this.temp)},"tint":${this.num(this.tint)},"saturation":${this.num(this.saturation)},` +
      `"fade":${this.num(this.fade)},"glow":${this.num(this.glow)},"whites":${this.num(this.whites)},"blacks":${this.num(this.blacks)},` +
      `"range":${this.num(this.range)},"presat":${this.num(this.presat)},` +
      `"neutral":${this.neutral},"source":"${this.useBaseOnly ? 'base' : 'measured'}","border":0.10`;
    if (this.toneOverride.length > 0) {
      s = s + `,"tone":"${this.toneOverride}"`;
    }
    if (this.lookOverride.length > 0) {
      s = s + `,"look":"${this.lookOverride}"`;
    }
    if (this.wbOverride.length > 0) {
      s = s + `,"wb":"${this.wbOverride}"`;
    }
    if (this.monoMode === 1) {
      s = s + ',"monochrome":true';
    } else if (this.monoMode === 2) {
      s = s + ',"monochrome":false';
    }
    return s + '}';
  }

  render(): void {
    try {
      const r = JSON.parse(lc.render(this.argsJson())) as FilmRender;
      if (!r.ok) {
        this.status = 'error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.before = r.before;
      this.after = r.after;
      this.pw = r.preview_w;
      this.ph = r.preview_h;
      this.hasResult = true;
      this.hist = r.stats.hist;

      const st = r.stats;
      const r255 = (v: number): string => (v * 255).toFixed(1);
      this.statLine = `after mean rgb(${r255(st.mean[0])}, ${r255(st.mean[1])}, ${r255(st.mean[2])}) · luma ${st.luma_mean.toFixed(3)} ± ${st.luma_std.toFixed(3)} · ` +
        `clip ${(st.clip_black * 100).toFixed(1)}% / ${(st.clip_white * 100).toFixed(1)}% · error vs scene ${st.error_vs_scene_255.toFixed(1)}/255 ` +
        `(bias ${st.bias_255[0].toFixed(1)}, ${st.bias_255[1].toFixed(1)}, ${st.bias_255[2].toFixed(1)})`;

      const pa = r.params;
      this.paramLine = `${r.preset.name}: tone ${pa.tone} · look ${pa.look} · wb ${pa.wb} · mono ${pa.monochrome} · ` +
        `exp ${pa.exposure} · bright ${pa.brightness} · contrast ${pa.contrast} · temp ${pa.temp} · tint ${pa.tint} · sat ${pa.saturation} · ` +
        `range ${pa.range} · presat ${pa.presat} · fade ${pa.fade} · glow ${pa.glow}`;

      const m = r.measurement.result;
      if (m.ok && m.base !== undefined && m.black !== undefined && m.white !== undefined && m.balance !== undefined) {
        this.measLine = `analysis source: ${r.analysis.source} · measured base (${m.base[0].toFixed(2)}, ${m.base[1].toFixed(2)}, ${m.base[2].toFixed(2)}) · ` +
          `white (${m.white[0].toFixed(2)}, ${m.white[1].toFixed(2)}, ${m.white[2].toFixed(2)}) · balance (${m.balance[0].toFixed(2)}, ${m.balance[1].toFixed(2)}, ${m.balance[2].toFixed(2)}) · neutral ${r.measurement.neutral}`;
      } else {
        this.measLine = `analysis source: ${r.analysis.source} · measurement: ${m.error !== undefined ? m.error : 'unavailable'}`;
      }
      this.presetLine = `preset recipe: base (${r.preset.base.join(', ')}) · gamma (${r.preset.gamma.join(', ')}) · preset contrast ${r.preset.contrast} temp ${r.preset.temp} tint ${r.preset.tint} sat ${r.preset.saturation}`;
      this.status = `lightcraft_film::Converter::convert on ${r.width}×${r.height} synthetic colour negative (${r.tag})`;
      this.drawPreview();
      this.drawHist();
    } catch (e) {
      this.status = 'NAPI render failed';
    }
  }

  drawPreview(): void {
    if (!this.canvasReady) {
      return;
    }
    const cells = this.showAfter ? this.after : this.before;
    try {
      this.ctx.fillStyle = '#000000';
      this.ctx.fillRect(0, 0, this.ctx.width, this.ctx.height);
      for (let y = 0; y < this.ph; y++) {
        for (let x = 0; x < this.pw; x++) {
          const idx = y * this.pw + x;
          if (idx < cells.length) {
            this.ctx.fillStyle = cells[idx];
            this.ctx.fillRect(x * 10, y * 10, 10, 10);
          }
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  drawHist(): void {
    if (!this.histReady) {
      return;
    }
    try {
      const w = 340;
      const h = 60;
      this.histCtx.fillStyle = '#f8fafc';
      this.histCtx.fillRect(0, 0, w, h);
      let maxV = 1;
      for (let i = 0; i < this.hist.length; i++) {
        if (this.hist[i] > maxV) {
          maxV = this.hist[i];
        }
      }
      const bw = w / Math.max(1, this.hist.length);
      for (let i = 0; i < this.hist.length; i++) {
        const bh = Math.round((this.hist[i] / maxV) * (h - 4));
        this.histCtx.fillStyle = '#0f766e';
        this.histCtx.fillRect(i * bw + 1, h - bh, bw - 2, bh);
      }
    } catch (e) {
      // canvas not ready
    }
  }

  selectPreset(i: number): void {
    this.presetIdx = i;
    this.toneIdx = 0;
    this.lookIdx = 0;
    this.wbIdx = 0;
    this.toneOverride = '';
    this.lookOverride = '';
    this.wbOverride = '';
    this.monoMode = 0;
    this.render();
  }

  cycleTone(): void {
    this.toneIdx = (this.toneIdx + 1) % (this.tones.length + 1);
    this.toneOverride = this.toneIdx === 0 ? '' : this.tones[this.toneIdx - 1];
    this.render();
  }

  cycleLook(): void {
    this.lookIdx = (this.lookIdx + 1) % (this.looks.length + 1);
    this.lookOverride = this.lookIdx === 0 ? '' : this.looks[this.lookIdx - 1];
    this.render();
  }

  cycleWb(): void {
    this.wbIdx = (this.wbIdx + 1) % (this.wbs.length + 1);
    this.wbOverride = this.wbIdx === 0 ? '' : this.wbs[this.wbIdx - 1];
    this.render();
  }

  cycleMono(): void {
    this.monoMode = (this.monoMode + 1) % 3;
    this.render();
  }

  toneLabel(): string {
    return this.toneOverride.length > 0 ? this.toneOverride : '(preset default)';
  }

  lookLabel(): string {
    return this.lookOverride.length > 0 ? this.lookOverride : '(preset default)';
  }

  wbLabel(): string {
    return this.wbOverride.length > 0 ? this.wbOverride : '(preset default)';
  }

  monoLabel(): string {
    if (this.monoMode === 1) {
      return 'forced ON (B&W film)';
    }
    if (this.monoMode === 2) {
      return 'forced OFF';
    }
    return 'from preset';
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('LightCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        // preview canvas: synthetic negative -> positive through Rust converter
        Canvas(this.ctx)
          .width(360)
          .height(240)
          .backgroundColor('#000000')
          .borderRadius(4)
          .onReady(() => {
            this.canvasReady = true;
            this.drawPreview();
          })
        Row({ space: 8 }) {
          Button('Negative scan').fontSize(12).height(28)
            .backgroundColor(this.showAfter ? '#9ca3af' : '#0f766e')
            .onClick(() => { this.showAfter = false; this.drawPreview(); })
          Button('Positive (Rust)').fontSize(12).height(28)
            .backgroundColor(this.showAfter ? '#0f766e' : '#9ca3af')
            .onClick(() => { this.showAfter = true; this.drawPreview(); })
          Text('luma histogram').fontSize(11).fontColor('#6b7280')
        }.width('100%')
        Canvas(this.histCtx)
          .width(340)
          .height(60)
          .backgroundColor('#f8fafc')
          .borderRadius(4)
          .onReady(() => {
            this.histReady = true;
            this.drawHist();
          })

        if (this.hasResult) {
          Column({ space: 2 }) {
            Text(this.statLine).fontSize(11).fontColor('#0f172a').width('100%')
            Text(this.paramLine).fontSize(11).fontColor('#334155').width('100%')
            Text(this.measLine).fontSize(11).fontColor('#334155').width('100%')
            Text(this.presetLine).fontSize(10).fontColor('#64748b').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        // film stock presets (lightcraft-film PRESETS)
        Text('Film stock preset (Preset::parse / Preset::params)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.presetNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.presetIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.selectPreset(i); })
          }, (name: string) => name)
        }.width('100%')

        // overrides: tone profile / look / white balance / monochrome / analysis source
        Flex({ wrap: FlexWrap.Wrap }) {
          Button(`tone: ${this.toneLabel()}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.toneOverride.length > 0 ? '#7c3aed' : '#94a3b8')
            .onClick(() => { this.cycleTone(); })
          Button(`look: ${this.lookLabel()}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.lookOverride.length > 0 ? '#7c3aed' : '#94a3b8')
            .onClick(() => { this.cycleLook(); })
          Button(`wb: ${this.wbLabel()}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.wbOverride.length > 0 ? '#7c3aed' : '#94a3b8')
            .onClick(() => { this.cycleWb(); })
          Button(`monochrome: ${this.monoLabel()}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.monoMode !== 0 ? '#7c3aed' : '#94a3b8')
            .onClick(() => { this.cycleMono(); })
          Button(`analysis: ${this.useBaseOnly ? 'base only' : 'measured'}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.useBaseOnly ? '#d97706' : '#0f766e')
            .onClick(() => { this.useBaseOnly = !this.useBaseOnly; this.render(); })
          Button(`neutral balance: ${this.neutral ? 'ON' : 'OFF'}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
            .backgroundColor(this.neutral ? '#0f766e' : '#94a3b8')
            .onClick(() => { this.neutral = !this.neutral; this.render(); })
        }.width('100%')

        // sliders
        Text('Slider ranges follow the Convert Negative panel (exposure stops; ±50 bipolars; 0..100 amounts)').fontSize(11).fontColor('#374151').width('100%')

        Row({ space: 6 }) {
          Text('exposure').fontSize(11).width(78)
          Slider({ value: this.exposure, min: -3, max: 3, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.exposure = v; this.render(); })
          Text(this.exposure.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('brightness').fontSize(11).width(78)
          Slider({ value: this.adjBright, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.adjBright = v; this.render(); })
          Text(this.adjBright.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('contrast').fontSize(11).width(78)
          Slider({ value: this.adjContrast, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.adjContrast = v; this.render(); })
          Text(this.adjContrast.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('temp').fontSize(11).width(78)
          Slider({ value: this.temp, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.temp = v; this.render(); })
          Text(this.temp.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('tint').fontSize(11).width(78)
          Slider({ value: this.tint, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.tint = v; this.render(); })
          Text(this.tint.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('saturation').fontSize(11).width(78)
          Slider({ value: this.saturation, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.saturation = v; this.render(); })
          Text(this.saturation.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('fade').fontSize(11).width(78)
          Slider({ value: this.fade, min: -100, max: 100, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.fade = v; this.render(); })
          Text(this.fade.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('glow').fontSize(11).width(78)
          Slider({ value: this.glow, min: -100, max: 100, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.glow = v; this.render(); })
          Text(this.glow.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('whites').fontSize(11).width(78)
          Slider({ value: this.whites, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.whites = v; this.render(); })
          Text(this.whites.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('blacks').fontSize(11).width(78)
          Slider({ value: this.blacks, min: -50, max: 50, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.blacks = v; this.render(); })
          Text(this.blacks.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('range stops').fontSize(11).width(78)
          Slider({ value: this.range, min: 1, max: 10, step: 0.5 }).layoutWeight(1)
            .onChange((v: number) => { this.range = v; this.render(); })
          Text(this.range.toFixed(1)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('presat').fontSize(11).width(78)
          Slider({ value: this.presat, min: 1, max: 5, step: 0.1 }).layoutWeight(1)
            .onChange((v: number) => { this.presat = v; this.render(); })
          Text(this.presat.toFixed(1)).fontSize(11).width(44)
        }.width('100%')

        Text('Procedural test negative: exposed through the film model (base [0.80, 0.52, 0.36] sRGB, scan gammas spread by SCAN_SPREAD) with a 10% unexposed film-base border; the Rust bridge measures it with lightcraft_film::measure::measure and converts every pixel with Converter::convert. “error vs scene” compares the positive with the ground-truth scene (0–255 scale).')
          .fontSize(11).fontColor('#6b7280').width('100%')
        Text('Limitation: the ArkUI page drives the real lightcraft-film crate on a synthetic scan; RAW/HEIC/TIFF I/O, the egui layer and GPU paths are not included in this port. Not yet run on a physical HarmonyOS device.')
          .fontSize(11).fontColor('#6b7280').width('100%')
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
