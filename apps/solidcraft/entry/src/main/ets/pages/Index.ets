import sc from 'libsolidcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
  crates: string[];
  core: string;
}

interface UnitInfo {
  id: string;
  suffix: string;
  scale: number;
}

interface PaletteEntry {
  hex: string;
  rgb: number[];
}

interface Catalog {
  shapes: string[];
  units: UnitInfo[];
  palette: PaletteEntry[];
}

interface DimOut {
  label: string;
  mm: number;
  text: string;
}

interface ColorOut {
  input: string;
  hex: string;
  rgb: number[];
  linear: number[];
  roundtrip: number[];
  gamma: number;
}

interface SolidInfo {
  volume: number;
  volume_mm3: number;
  area: number;
  area_mm2: number;
  volume_text: string;
  vertices: number;
  edges: number;
  units_suffix: string;
}

interface SolidResult {
  ok: boolean;
  error?: string;
  tag: string;
  shape: string;
  verts: number[][];
  edges: number[][];
  screen: number[][];
  dims: DimOut[];
  color: ColorOut;
  units: UnitInfo;
  info: SolidInfo;
  via: string[];
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State status: string = '';
  @State shapeNames: string[] = [];
  @State shapeIdx: number = 0;
  @State unitNames: string[] = [];
  @State unitIdx: number = 0;
  @State paletteHex: string[] = [];
  @State colorIdx: number = 0;

  @State w: number = 60;
  @State h: number = 40;
  @State d: number = 25;
  @State yaw: number = 35;
  @State pitch: number = 25;
  @State segments: number = 24;
  @State decimals: number = 2;

  @State dimsLine: string = '';
  @State infoLine: string = '';
  @State colorLine: string = '';
  @State viaLine: string = '';
  @State hasResult: boolean = false;

  private screen: number[][] = [];
  private edges: number[][] = [];
  private canvasReady: boolean = false;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private ctx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private cw: number = 300;
  private ch: number = 300;

  aboutToAppear(): void {
    try {
      const v = JSON.parse(sc.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} · ${v.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    try {
      const c = JSON.parse(sc.catalog()) as Catalog;
      this.shapeNames = c.shapes;
      const un: string[] = [];
      for (let i = 0; i < c.units.length; i++) {
        un.push(c.units[i].id);
      }
      this.unitNames = un;
      const ph: string[] = [];
      for (let i = 0; i < c.palette.length; i++) {
        ph.push(c.palette[i].hex);
      }
      this.paletteHex = ph;
    } catch (e) {
      this.status = 'catalog query failed';
    }
    this.render();
  }

  num(v: number): string {
    return v.toFixed(2);
  }

  argsJson(): string {
    const shape = this.shapeNames.length > 0 ? this.shapeNames[this.shapeIdx] : 'box';
    const units = this.unitNames.length > 0 ? this.unitNames[this.unitIdx] : 'mm';
    const color = this.paletteHex.length > 0 ? this.paletteHex[this.colorIdx] : '#2563eb';
    return `{"shape":"${shape}","w":${this.num(this.w)},"h":${this.num(this.h)},"d":${this.num(this.d)},` +
      `"yaw":${this.num(this.yaw)},"pitch":${this.num(this.pitch)},"segments":${this.segments.toFixed(0)},` +
      `"units":"${units}","decimals":${this.decimals.toFixed(0)},"color":"${color}"}`;
  }

  render(): void {
    try {
      const r = JSON.parse(sc.solid(this.argsJson())) as SolidResult;
      if (!r.ok) {
        this.status = 'error: ' + (r.error !== undefined ? r.error : '?');
        return;
      }
      this.screen = r.screen;
      this.edges = r.edges;
      this.hasResult = true;
      this.dimsLine = `W ${r.dims[0].text} · H ${r.dims[1].text} · D ${r.dims[2].text}  (mm: ${r.dims[0].mm} / ${r.dims[1].mm} / ${r.dims[2].mm})`;
      this.infoLine = `volume ${r.info.volume_text} (${r.info.volume_mm3} mm³) · surface ${r.info.area} ${r.info.units_suffix}² · ` +
        `${r.info.vertices} vertices · ${r.info.edges} edges · shape ${r.shape}`;
      this.colorLine = `color ${r.color.hex} = rgb(${r.color.rgb.join(', ')}) · linear(${r.color.linear.join(', ')}) · sRGB round-trip rgb(${r.color.roundtrip.join(', ')}) · srgb::encode(0.5)=${r.color.gamma}`;
      this.viaLine = `via ${r.via.join(' → ')} · ${r.tag}`;
      this.status = 'solidcraft_color + solidcraft_display_units projected solid';
      this.drawSolid();
    } catch (e) {
      this.status = 'NAPI solid failed';
    }
  }

  drawSolid(): void {
    if (!this.canvasReady) {
      return;
    }
    try {
      const pad = 24;
      const span = Math.min(this.cw, this.ch) - pad * 2;
      this.ctx.fillStyle = '#0f172a';
      this.ctx.fillRect(0, 0, this.cw, this.ch);
      const hex = this.paletteHex.length > 0 ? this.paletteHex[this.colorIdx] : '#2563eb';
      this.ctx.strokeStyle = '#94a3b8';
      this.ctx.lineWidth = 1;
      this.ctx.beginPath();
      this.ctx.moveTo(pad, this.ch - pad);
      this.ctx.lineTo(pad + span, this.ch - pad);
      this.ctx.moveTo(pad, this.ch - pad);
      this.ctx.lineTo(pad, pad);
      this.ctx.stroke();
      this.ctx.strokeStyle = hex;
      this.ctx.lineWidth = 2;
      for (let i = 0; i < this.edges.length; i++) {
        const a = this.edges[i][0];
        const b = this.edges[i][1];
        if (a < this.screen.length && b < this.screen.length) {
          const x1 = pad + this.screen[a][0] * span;
          const y1 = pad + this.screen[a][1] * span;
          const x2 = pad + this.screen[b][0] * span;
          const y2 = pad + this.screen[b][1] * span;
          this.ctx.beginPath();
          this.ctx.moveTo(x1, y1);
          this.ctx.lineTo(x2, y2);
          this.ctx.stroke();
        }
      }
      this.ctx.fillStyle = '#e2e8f0';
      for (let i = 0; i < this.screen.length; i++) {
        const x = pad + this.screen[i][0] * span;
        const y = pad + this.screen[i][1] * span;
        this.ctx.beginPath();
        this.ctx.arc(x, y, 2.5, 0, Math.PI * 2);
        this.ctx.fill();
      }
    } catch (e) {
      // canvas not ready
    }
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('SolidCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Canvas(this.ctx)
          .width(300)
          .height(300)
          .backgroundColor('#0f172a')
          .borderRadius(4)
          .onReady(() => {
            this.canvasReady = true;
            this.drawSolid();
          })
        Text('Orthographic projection of the parametric solid in millimetres; edges and vertices are computed by the Rust bridge from solidcraft_display_units::unit_scale / format_length and coloured with solidcraft_color::hex / srgb.')
          .fontSize(11).fontColor('#6b7280').width('100%')

        if (this.hasResult) {
          Column({ space: 2 }) {
            Text(this.dimsLine).fontSize(11).fontColor('#0f172a').width('100%')
            Text(this.infoLine).fontSize(11).fontColor('#334155').width('100%')
            Text(this.colorLine).fontSize(10).fontColor('#334155').width('100%')
            Text(this.viaLine).fontSize(10).fontColor('#64748b').width('100%')
          }.width('100%').padding(8).backgroundColor('#f1f5f9').borderRadius(8)
        }
        Text(this.status).fontSize(11).fontColor('#1d4ed8').width('100%')

        Text('Shape').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.shapeNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.shapeIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.shapeIdx = i; this.render(); })
          }, (name: string) => name)
        }.width('100%')

        Text('Display units (solidcraft_display_units::unit_scale / format_length)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.unitNames, (name: string, i: number) => {
            Button(name).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.unitIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.unitIdx = i; this.render(); })
          }, (name: string) => name)
        }.width('100%')

        Text('Surface colour (solidcraft_color::hex::parse / srgb::decode8)').fontSize(13).fontWeight(FontWeight.Medium).width('100%')
        Flex({ wrap: FlexWrap.Wrap }) {
          ForEach(this.paletteHex, (hex: string, i: number) => {
            Button(hex).fontSize(11).height(26).margin({ right: 6, bottom: 4 })
              .backgroundColor(this.colorIdx === i ? '#0f766e' : '#94a3b8')
              .onClick(() => { this.colorIdx = i; this.render(); })
          }, (hex: string) => hex)
        }.width('100%')

        Row({ space: 6 }) {
          Text('width mm').fontSize(11).width(78)
          Slider({ value: this.w, min: 10, max: 200, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.w = v; this.render(); })
          Text(this.w.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('height mm').fontSize(11).width(78)
          Slider({ value: this.h, min: 10, max: 200, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.h = v; this.render(); })
          Text(this.h.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('depth mm').fontSize(11).width(78)
          Slider({ value: this.d, min: 10, max: 200, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.d = v; this.render(); })
          Text(this.d.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('yaw°').fontSize(11).width(78)
          Slider({ value: this.yaw, min: -180, max: 180, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.yaw = v; this.render(); })
          Text(this.yaw.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('pitch°').fontSize(11).width(78)
          Slider({ value: this.pitch, min: -89, max: 89, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.pitch = v; this.render(); })
          Text(this.pitch.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('segments').fontSize(11).width(78)
          Slider({ value: this.segments, min: 6, max: 48, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.segments = v; this.render(); })
          Text(this.segments.toFixed(0)).fontSize(11).width(44)
        }.width('100%')
        Row({ space: 6 }) {
          Text('decimals').fontSize(11).width(78)
          Slider({ value: this.decimals, min: 0, max: 4, step: 1 }).layoutWeight(1)
            .onChange((v: number) => { this.decimals = v; this.render(); })
          Text(this.decimals.toFixed(0)).fontSize(11).width(44)
        }.width('100%')

        Text('Limitation: the ArkUI page drives solidcraft-color and solidcraft-display-units on a bridge-generated parametric mesh; the solidcore B-rep kernel (excluded from the upstream tarball) and the egui desktop UI are not part of this port. Not yet run on a physical HarmonyOS device.')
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
