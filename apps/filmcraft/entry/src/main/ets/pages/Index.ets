import fc from 'libfilmcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface ClipState {
  name: string;
  start: number;
  dur: number;
  transition: number;
}

interface RectOut {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface ClipOut {
  index: number;
  name: string;
  start: number;
  dur: number;
  end: number;
  transition: number;
  tc_in: string;
  tc_out: string;
  rect: RectOut;
  visible: boolean;
  selected: boolean;
  under_playhead: boolean;
}

interface TimelineResult {
  ok: boolean;
  error?: string;
  op: string;
  message: string;
  fps: number;
  total: number;
  total_tc: string;
  playhead: number;
  playhead_tc: string;
  playhead_frame: number;
  playhead_x: number;
  clips: ClipOut[];
  clips_state: ClipState[];
}

interface GradeParams {
  exposure: number;
  contrast: number;
  saturation: number;
  temperature: number;
  tint: number;
  lift: number;
}

interface GradeStats {
  mean: number[];
  luma_mean: number;
  clipped_pct: number;
}

interface GradeResult {
  ok: boolean;
  error?: string;
  tag: string;
  clip: string;
  width: number;
  height: number;
  cells: string[];
  hist: number[];
  stats: GradeStats;
  params: GradeParams;
  transfer_srgb_half: number;
  transfer_rec709_half: number;
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State opMessage: string = '';
  @State clipsJson: string = '[]';
  @State fps: number = 30;
  @State playhead: number = 0;
  @State selIdx: number = 0;
  @State selDur: number = 4;
  @State selName: string = '';
  @State selTc: string = '';
  @State totalTc: string = '';
  @State playTc: string = '';
  @State trimAmt: number = 0.25;
  @State clipNames: string[] = [];

  @State exposure: number = 0;
  @State contrastV: number = 1;
  @State saturation: number = 1;
  @State temperature: number = 0;
  @State tint: number = 0;
  @State lift: number = 0;
  @State gradeLine: string = '';
  @State hasGrade: boolean = false;

  private tCanvasReady: boolean = false;
  private pCanvasReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private pSettings: RenderingContextSettings = new RenderingContextSettings(true);
  private pCtx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.pSettings);
  private clips: ClipOut[] = [];
  private cells: string[] = [];
  private pw: number = 48;
  private ph: number = 27;

  aboutToAppear(): void {
    try {
      const v = JSON.parse(fc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.timeline('', 0, 0);
    this.grade();
  }

  num(v: number): string {
    return v.toFixed(3);
  }

  timeline(op: string, index: number, value: number): void {
    try {
      const clipsArr = JSON.parse(this.clipsJson) as ClipState[];
      let inSec = 0.25;
      let outSec = this.selDur > 0 ? this.selDur : 4;
      let at = this.playhead;
      if (op === 'trim') {
        inSec = this.trimAmt;
        outSec = (this.selDur > 0 ? this.selDur : 4) - this.trimAmt;
      }
      if (op === 'split') {
        at = this.playhead;
      }
      const args = `{"clips":${JSON.stringify(clipsArr)},"fps":${this.fps.toFixed(2)},"playhead":${this.num(this.playhead)},` +
        `"op":"${op}","index":${index},"in":${this.num(inSec)},"out":${this.num(outSec)},"at":${this.num(at)},` +
        `"value":${this.num(value)},"name":"clip ${clipsArr.length + 1}"}`;
      const r = JSON.parse(fc.timeline(args)) as TimelineResult;
      if (!r.ok) {
        this.status = 'timeline error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.clips = r.clips;
      this.clipsJson = JSON.stringify(r.clips_state);
      this.opMessage = `${r.op.length > 0 ? r.op : 'refresh'}: ${r.message}`;
      this.totalTc = r.total_tc;
      this.playTc = r.playhead_tc;
      if (this.playhead > r.total) {
        this.playhead = r.total;
      }
      const names: string[] = [];
      for (let i = 0; i < r.clips.length; i++) {
        names.push(r.clips[i].name);
      }
      this.clipNames = names;
      if (this.selIdx >= r.clips.length) {
        this.selIdx = r.clips.length > 0 ? r.clips.length - 1 : 0;
      }
      if (r.clips.length > 0) {
        const c = r.clips[this.selIdx];
        this.selDur = c.dur;
        this.selName = c.name;
        this.selTc = `${c.tc_in} → ${c.tc_out}`;
      }
      this.status = `filmcraft_geom::Rect / Affine timeline · ${r.clips.length} clips · total ${r.total} s · ${this.fps} fps`;
      this.drawTimeline();
    } catch (e) {
      this.status = 'NAPI timeline failed';
    }
  }

  drawTimeline(): void {
    if (!this.tCanvasReady) {
      return;
    }
    try {
      const W = 340;
      const H = 84;
      this.ctx.fillStyle = '#0f172a';
      this.ctx.fillRect(0, 0, W, H);
      for (let i = 0; i < this.clips.length; i++) {
        const c = this.clips[i];
        const x = 8 + c.rect.x * (W - 16);
        const y = 12;
        const w = Math.max(2, c.rect.w * (W - 16));
        const h = 34;
        this.ctx.fillStyle = c.selected ? '#f59e0b' : (c.under_playhead ? '#0ea5e9' : '#475569');
        this.ctx.fillRect(x, y, w, h);
        if (c.transition > 0) {
          const tw = Math.min(w, (c.transition / Math.max(0.01, this.totalDur())) * (W - 16));
          this.ctx.fillStyle = '#a855f7';
          this.ctx.fillRect(x + w - tw, y, tw, 4);
          this.ctx.fillRect(x, y, tw, 4);
        }
      }
      const px = 8 + (this.playhead / Math.max(0.01, this.totalDur())) * (W - 16);
      this.ctx.strokeStyle = '#ef4444';
      this.ctx.lineWidth = 2;
      this.ctx.beginPath();
      this.ctx.moveTo(px, 4);
      this.ctx.lineTo(px, H - 4);
      this.ctx.stroke();
    } catch (e) {
      // canvas not ready
    }
  }

  totalDur(): number {
    let t = 0;
    for (let i = 0; i < this.clips.length; i++) {
      if (this.clips[i].end > t) {
        t = this.clips[i].end;
      }
    }
    return t;
  }

  grade(): void {
    try {
      const args = `{"exposure":${this.num(this.exposure)},"contrast":${this.num(this.contrastV)},"saturation":${this.num(this.saturation)},` +
        `"temperature":${this.num(this.temperature)},"tint":${this.num(this.tint)},"lift":${this.num(this.lift)},` +
        `"clip":"${this.selName.length > 0 ? this.selName : 'A-roll'}"}`;
      const r = JSON.parse(fc.grade(args)) as GradeResult;
      if (!r.ok) {
        this.status = 'grade error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.cells = r.cells;
      this.pw = r.width;
      this.ph = r.height;
      this.hasGrade = true;
      const st = r.stats;
      this.gradeLine = `mean rgb(${st.mean[0]}, ${st.mean[1]}, ${st.mean[2]}) · luma ${st.luma_mean} · clipped ${st.clipped_pct}% · ` +
        `sRGB transfer of 0.5 → ${r.transfer_srgb_half} · Rec.709 → ${r.transfer_rec709_half}`;
      this.drawPreview();
    } catch (e) {
      this.status = 'NAPI grade failed';
    }
  }

  drawPreview(): void {
    if (!this.pCanvasReady) {
      return;
    }
    try {
      const cell = 6;
      this.pCtx.fillStyle = '#000000';
      this.pCtx.fillRect(0, 0, this.pw * cell, this.ph * cell);
      for (let y = 0; y < this.ph; y++) {
        for (let x = 0; x < this.pw; x++) {
          const idx = y * this.pw + x;
          if (idx < this.cells.length) {
            this.pCtx.fillStyle = this.cells[idx];
            this.pCtx.fillRect(x * cell, y * cell, cell, cell);
          }
        }
      }
    } catch (e) {
      // canvas not ready
    }
  }

  render(): void {
    this.timeline('', this.selIdx, 0);
    this.grade();
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('FilmCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Text(`Timeline (${this.fps} fps) · total ${this.totalTc} · playhead ${this.playTc}`)
          .fontSize(12).fontColor('#0f172a').width('100%')
        Canvas(this.ctx)
          .width(340)
          .height(84)
          .backgroundColor('#0f172a')
          .borderRadius(4)
          .onReady(() => {
            this.tCanvasReady = true;
            this.drawTimeline();
          })
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.clipNames, (name: string, i: number) => {
            Button(`${i + 1}. ${name}`).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.selIdx === i ? '#f59e0b' : '#94a3b8')
              .onClick(() => { this.selIdx = i; this.render(); })
          }, (name: string, i: number) => `${i}-${name}`)
        }.width('100%')

        Row({ space: 6 }) {
          Text('playhead s').fontSize(11).width(78)
          Slider({ value: this.playhead, min: 0, max: 20, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.playhead = v; this.timeline('', this.selIdx, 0); })
          Text(this.playTc).fontSize(10).width(90)
        }.width('100%')
        Row({ space: 6 }) {
          Text('trim amount').fontSize(11).width(78)
          Slider({ value: this.trimAmt, min: 0.05, max: 1.5, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.trimAmt = v; })
          Text(this.trimAmt.toFixed(2)).fontSize(11).width(44)
        }.width('100%')

        Flex({ wrap: FlexWrap.Wrap }) {
          Button('Trim in / out').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#0f766e')
            .onClick(() => { this.timeline('trim', this.selIdx, 0); })
          Button('Split at playhead').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#0f766e')
            .onClick(() => { this.timeline('split', this.selIdx, 0); })
          Button('Transition +').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#7c3aed')
            .onClick(() => { this.timeline('transition', this.selIdx, this.selDur > 0.5 ? 0.5 : 0.0); })
          Button('Transition -').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#7c3aed')
            .onClick(() => { this.timeline('transition', this.selIdx, 0.0); })
          Button('Ripple delete').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#dc2626')
            .onClick(() => { this.timeline('ripple', this.selIdx, 0); })
          Button('Append clip').fontSize(11).height(28).margin({ right: 6, bottom: 4 }).backgroundColor('#0f766e')
            .onClick(() => { this.timeline('append', this.selIdx, 2.0); })
        }.width('100%')
        Text(`selected ${this.selIdx + 1}: ${this.selName} · ${this.selTc} · ${this.selDur.toFixed(2)} s  —  ${this.opMessage}`)
          .fontSize(11).fontColor('#334155').width('100%')

        Text('Colour grade preview (filmcraft_color::srgb_to_linear → rgb_to_ycbcr Rec.709 → ycbcr_to_rgb → linear_to_srgb)')
          .fontSize(12).fontWeight(FontWeight.Medium).width('100%')
        Canvas(this.pCtx)
          .width(288)
          .height(162)
          .backgroundColor('#000000')
          .borderRadius(4)
          .onReady(() => {
            this.pCanvasReady = true;
            this.drawPreview();
          })
        if (this.hasGrade) {
          Text(this.gradeLine).fontSize(11).fontColor('#0f172a').width('100%')
        }
        Row({ space: 6 }) {
          Text('exposure').fontSize(11).width(78)
          Slider({ value: this.exposure, min: -2, max: 2, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.exposure = v; this.grade(); })
          Text(this.exposure.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('contrast').fontSize(11).width(78)
          Slider({ value: this.contrastV, min: 0.4, max: 2, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.contrastV = v; this.grade(); })
          Text(this.contrastV.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('saturation').fontSize(11).width(78)
          Slider({ value: this.saturation, min: 0, max: 2, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.saturation = v; this.grade(); })
          Text(this.saturation.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('temperature').fontSize(11).width(78)
          Slider({ value: this.temperature, min: -1, max: 1, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.temperature = v; this.grade(); })
          Text(this.temperature.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('tint').fontSize(11).width(78)
          Slider({ value: this.tint, min: -1, max: 1, step: 0.05 }).layoutWeight(1)
            .onChange((v: number) => { this.tint = v; this.grade(); })
          Text(this.tint.toFixed(2)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('lift').fontSize(11).width(78)
          Slider({ value: this.lift, min: -0.3, max: 0.3, step: 0.01 }).layoutWeight(1)
            .onChange((v: number) => { this.lift = v; this.grade(); })
          Text(this.lift.toFixed(2)).fontSize(11).width(44)
        }.width('100%')

        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')
        Text('Limitation: the ArkUI page drives filmcraft-color and filmcraft-geom on a bridge-generated clip list and procedural frame; the filmcraft-time / craft-timeline crates, media codecs and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
