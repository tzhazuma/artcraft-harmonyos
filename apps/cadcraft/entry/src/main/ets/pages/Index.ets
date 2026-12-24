import cad from 'libcadcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream: string;
  crates: string[];
}

interface Pt {
  x: number;
  y: number;
}

interface Hit {
  x: number;
  y: number;
  t?: number;
  u?: number;
}

interface LineCircleResult {
  ok: boolean;
  error?: string;
  count?: number;
  hits?: Hit[];
  line_length?: number;
}

interface PointResult {
  ok: boolean;
  error?: string;
  point?: Pt;
  intersect?: boolean;
  segment_intersection?: boolean;
  parallel?: boolean;
  infinite?: Hit | null;
}

interface LinePointLike {
  ok: boolean;
  error?: string;
  point?: Pt;
  segment_intersection?: boolean;
  parallel?: boolean;
  infinite?: Hit | null;
}

interface OffsetResult {
  ok: boolean;
  error?: string;
  a?: Pt;
  b?: Pt;
  length?: number;
  source_midpoint_distance?: number;
}

interface CircleCircleResult {
  ok: boolean;
  error?: string;
  count?: number;
  points?: Pt[];
  center_distance?: number;
}

interface Circle3ptResult {
  ok: boolean;
  error?: string;
  collinear?: boolean;
  center?: Pt;
  radius?: number;
}

interface CirclePoint {
  x: number;
  y: number;
}

interface ArcResult {
  ok: boolean;
  error?: string;
  collinear?: boolean;
  center?: Pt;
  radius?: number;
  start_point?: Pt;
  end_point?: Pt;
  mid_point?: Pt;
  sweep_deg?: number;
  length?: number;
  bounds?: Bounds;
}

interface Bounds {
  empty?: boolean;
  min?: Pt;
  max?: Pt;
  width?: number;
  height?: number;
}

interface PolylineResult {
  ok: boolean;
  error?: string;
  vertices?: number;
  closed?: boolean;
  segments?: number;
  length?: number;
  signed_area?: number;
  area?: number;
  bounds?: Bounds;
  centroid?: Pt | null;
  tessellated_points?: number;
  shoelace?: number;
}

interface SplineResult {
  ok: boolean;
  error?: string;
  point_count?: number;
  degree?: number;
  control_points?: number;
  domain?: number[];
  t?: number;
  point?: Pt;
  bounds?: Bounds;
  tessellated_points?: number;
}

interface TangentResult {
  ok: boolean;
  error?: string;
  count?: number;
  points?: CirclePoint[];
  inside?: boolean;
}

function n(v: number | undefined): string {
  if (v === undefined) {
    return '?';
  }
  return v.toFixed(3);
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';

  @State lineA: string = '-10,1;10,1';
  @State circleA: string = '0,0,5';
  @State lineCircleOut: string = '';

  @State lineB: string = '0,0;10,10';
  @State lineC: string = '0,10;10,0';
  @State lineLineOut: string = '';
  @State offsetDist: string = '2';
  @State offsetOut: string = '';
  @State circleT: string = '20,0';
  @State tangentOut: string = '';

  @State arcPts: string = '5,0;0,5;-5,0';
  @State arcOut: string = '';

  @State circle2: string = '6,0,5';
  @State circleCircleOut: string = '';

  @State polyPts: string = '0,0;10,0;10,5;0,5';
  @State polyOut: string = '';
  @State polyOpenOut: string = '';

  @State splinePts: string = '0,0;3,8;7,-4;10,5';
  @State splineT: string = '0.5';
  @State splineOut: string = '';

  aboutToAppear(): void {
    try {
      const info = JSON.parse(cad.version()) as VersionInfo;
      this.versionLine = `${info.bridge} ${info.version} · upstream ${info.upstream} · crates: ${info.crates.join(', ')}`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.intersectLineCircle();
    this.arcThrough3();
    this.measureClosed();
    this.evalSpline();
  }

  intersectLineCircle(): void {
    try {
      const r = JSON.parse(cad.lineCircle(this.lineA, this.circleA)) as LineCircleResult;
      if (!r.ok) {
        this.lineCircleOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const hits: Hit[] = r.hits !== undefined ? r.hits : [];
      const lines: string[] = [`${r.count ?? 0} intersection(s) of infinite line with circle`];
      for (const h of hits) {
        lines.push(`P(${n(h.x)}, ${n(h.y)})  t=${n(h.t)}`);
      }
      lines.push(`line length = ${n(r.line_length)}`);
      this.lineCircleOut = lines.join('\n');
    } catch (e) {
      this.lineCircleOut = 'NAPI call failed';
    }
  }

  intersectLineLine(): void {
    try {
      const r = JSON.parse(cad.lineLine(this.lineB, this.lineC)) as LinePointLike;
      if (!r.ok) {
        this.lineLineOut = 'error: ' + (r.error ?? '?');
        return;
      }
      if (r.segment_intersection && r.point !== undefined) {
        this.lineLineOut = `segments intersect at P(${n(r.point.x)}, ${n(r.point.y)})\n` +
          `infinite lines: t=${n(r.infinite?.t)}, u=${n(r.infinite?.u)}`;
      } else if (r.parallel) {
        this.lineLineOut = 'parallel lines — no intersection';
      } else {
        this.lineLineOut = `segments do not cross; infinite lines meet at P(${n(r.infinite?.x)}, ${n(r.infinite?.y)})`;
      }
    } catch (e) {
      this.lineLineOut = 'NAPI call failed';
    }
  }

  offsetLine(): void {
    try {
      const d: number = Number.parseFloat(this.offsetDist);
      const r = JSON.parse(cad.offsetLine(this.lineB, isNaN(d) ? 0 : d)) as OffsetResult;
      if (!r.ok) {
        this.offsetOut = 'error: ' + (r.error ?? '?');
        return;
      }
      this.offsetOut = `offset line: A(${n(r.a?.x)}, ${n(r.a?.y)}) → B(${n(r.b?.x)}, ${n(r.b?.y)}), ` +
        `midpoint moved ${n(r.source_midpoint_distance)} units, length ${n(r.length)}`;
    } catch (e) {
      this.offsetOut = 'NAPI call failed';
    }
  }

  tangentPoints(): void {
    try {
      const r = JSON.parse(cad.tangentPoints(this.circleA, this.circleT)) as TangentResult;
      if (!r.ok) {
        this.tangentOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const pts: CirclePoint[] = r.points !== undefined ? r.points : [];
      const parts: string[] = [`${r.count ?? 0} tangent point(s) from external point`];
      for (const p of pts) {
        parts.push(`T(${n(p.x)}, ${n(p.y)})`);
      }
      this.tangentOut = parts.join('\n');
    } catch (e) {
      this.tangentOut = 'NAPI call failed';
    }
  }

  arcThrough3(): void {
    try {
      const r = JSON.parse(cad.arc3pt(this.arcPts)) as ArcResult;
      if (!r.ok) {
        this.arcOut = 'error: ' + (r.error ?? '?');
        return;
      }
      if (r.collinear) {
        this.arcOut = 'points are collinear — no arc';
        return;
      }
      this.arcOut = `center C(${n(r.center?.x)}, ${n(r.center?.y)}), radius=${n(r.radius)}\n` +
        `sweep=${n(r.sweep_deg)}°, length=${n(r.length)}, mid=(${n(r.mid_point?.x)}, ${n(r.mid_point?.y)})\n` +
        `bounds ${n(r.bounds?.width)} × ${n(r.bounds?.height)}`;
    } catch (e) {
      this.arcOut = 'NAPI call failed';
    }
  }

  intersectCircles(): void {
    try {
      const r = JSON.parse(cad.circleCircle(this.circleA, this.circle2)) as CircleCircleResult;
      if (!r.ok) {
        this.circleCircleOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const pts: Pt[] = r.points !== undefined ? r.points : [];
      const lines: string[] = [`${r.count ?? 0} circle-circle intersection(s), center distance ${n(r.center_distance)}`];
      for (const p of pts) {
        lines.push(`P(${n(p.x)}, ${n(p.y)})`);
      }
      this.circleCircleOut = lines.join('\n');
    } catch (e) {
      this.circleCircleOut = 'NAPI call failed';
    }
  }

  measureClosed(): void {
    this.measure(true);
  }

  measureOpen(): void {
    this.measure(false);
  }

  measure(closed: boolean): void {
    try {
      const r = JSON.parse(cad.polyline(this.polyPts, closed ? 1 : 0)) as PolylineResult;
      if (!r.ok) {
        if (closed) {
          this.polyOut = 'error: ' + (r.error ?? '?');
        } else {
          this.polyOpenOut = 'error: ' + (r.error ?? '?');
        }
        return;
      }
      const c: Pt | null | undefined = r.centroid;
      const text: string = `${r.vertices ?? 0} vertices, ${r.segments ?? 0} segments, closed=${r.closed}\n` +
        `length=${n(r.length)}, signed area=${n(r.signed_area)}, |area|=${n(r.area)}\n` +
        `bounds ${n(r.bounds?.width)} × ${n(r.bounds?.height)}, centroid ` +
        (c !== undefined && c !== null ? `(${n(c.x)}, ${n(c.y)})` : 'n/a') +
        `\ntessellated vertices=${r.tessellated_points ?? 0}, shoelace=${n(r.shoelace)}`;
      if (closed) {
        this.polyOut = text;
      } else {
        this.polyOpenOut = text;
      }
    } catch (e) {
      if (closed) {
        this.polyOut = 'NAPI call failed';
      } else {
        this.polyOpenOut = 'NAPI call failed';
      }
    }
  }

  evalSpline(): void {
    try {
      const t: number = Number.parseFloat(this.splineT);
      const r = JSON.parse(cad.spline(this.splinePts, isNaN(t) ? 0.5 : t)) as SplineResult;
      if (!r.ok) {
        this.splineOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const dom: number[] = r.domain !== undefined ? r.domain : [0, 1];
      this.splineOut = `degree=${r.degree ?? 0}, control points=${r.control_points ?? 0}, fit points=${r.point_count ?? 0}\n` +
        `domain=[${n(dom[0])}, ${n(dom[1])}], t=${n(r.t)} → S(t)=(${n(r.point?.x)}, ${n(r.point?.y)})\n` +
        `bounds ${n(r.bounds?.width)} × ${n(r.bounds?.height)}, tessellated vertices=${r.tessellated_points ?? 0}`;
    } catch (e) {
      this.splineOut = 'NAPI call failed';
    }
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('CADCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Text('Line ∩ Circle · intersect::line_circle')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.lineA, placeholder: 'x1,y1;x2,y2' })
          .fontSize(14)
          .onChange((v: string) => { this.lineA = v; })
        TextInput({ text: this.circleA, placeholder: 'cx,cy,r' })
          .fontSize(14)
          .onChange((v: string) => { this.circleA = v; })
        Row({ space: 8 }) {
          Button('Intersect').onClick(() => { this.intersectLineCircle(); })
          Button('Tangents from point').backgroundColor('#6b7280').onClick(() => { this.tangentPoints(); })
        }
        Text(this.lineCircleOut).fontSize(13).width('100%')
        Text(this.tangentOut).fontSize(13).width('100%')

        Text('Arc through 3 points · Arc::from_3_points')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.arcPts, placeholder: 'x1,y1;x2,y2;x3,y3' })
          .fontSize(14)
          .onChange((v: string) => { this.arcPts = v; })
        Button('Build arc').onClick(() => { this.arcThrough3(); })
        Text(this.arcOut).fontSize(13).width('100%')

        Text('Line ∩ Line · offset · intersect')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.lineB, placeholder: 'line 1' })
          .fontSize(14)
          .onChange((v: string) => { this.lineB = v; })
        TextInput({ text: this.lineC, placeholder: 'line 2' })
          .fontSize(14)
          .onChange((v: string) => { this.lineC = v; })
        Row({ space: 8 }) {
          Button('Intersect lines').onClick(() => { this.intersectLineLine(); })
          TextInput({ text: this.offsetDist, placeholder: 'offset' })
            .width(70)
            .fontSize(14)
            .onChange((v: string) => { this.offsetDist = v; })
          Button('Offset L1').backgroundColor('#6b7280').onClick(() => { this.offsetLine(); })
        }
        Text(this.lineLineOut).fontSize(13).width('100%')
        Text(this.offsetOut).fontSize(13).width('100%')

        Text('Circle ∩ Circle')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.circle2, placeholder: 'cx,cy,r' })
          .fontSize(14)
          .onChange((v: string) => { this.circle2 = v; })
        Button('Intersect circles').onClick(() => { this.intersectCircles(); })
        Text(this.circleCircleOut).fontSize(13).width('100%')

        Text('Polyline metrics · Polyline + shoelace')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.polyPts, placeholder: 'x1,y1;x2,y2;...' })
          .fontSize(14)
          .onChange((v: string) => { this.polyPts = v; })
        Row({ space: 8 }) {
          Button('Closed (area)').onClick(() => { this.measureClosed(); })
          Button('Open (path)').onClick(() => { this.measureOpen(); })
        }
        Text(this.polyOut).fontSize(13).width('100%')
        Text(this.polyOpenOut).fontSize(13).width('100%')

        Text('Spline fit + evaluate · Spline::from_fit_points')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.splinePts, placeholder: 'x1,y1;x2,y2;...' })
          .fontSize(14)
          .onChange((v: string) => { this.splinePts = v; })
        Row({ space: 8 }) {
          TextInput({ text: this.splineT, placeholder: 't' })
            .width(90)
            .fontSize(14)
            .onChange((v: string) => { this.splineT = v; })
          Button('Evaluate S(t)').onClick(() => { this.evalSpline(); })
        }
        Text(this.splineOut).fontSize(13).width('100%')
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
