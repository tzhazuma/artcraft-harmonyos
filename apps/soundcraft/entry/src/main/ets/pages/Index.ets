import snd from 'libsoundcraft.so';

const WAVES: string[] = ['Sine', 'Square', 'Saw', 'Triangle', 'WhiteNoise', 'PinkNoise'];
const FILTERS: string[] = ['LowPass', 'HighPass', 'BandPass', 'Notch', 'Peak', 'LowShelf', 'HighShelf', 'AllPass', 'LowPass1', 'HighPass1'];

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream: string;
  plugin_count: number;
}

interface Stats {
  peak_db?: number;
  rms_db?: number;
  crest_db?: number;
  clipped?: boolean;
  zero_crossings?: number;
  dc_offset?: number;
  frames?: number;
}

interface Loudness {
  integrated_lufs?: number;
  momentary_lufs?: number;
  short_term_lufs?: number;
  true_peak_db?: number;
}

interface Spectral {
  peak_hz?: number;
  peak_db?: number;
  centroid_hz?: number;
  fft_size?: number;
}

interface AnalyzeResult {
  ok: boolean;
  error?: string;
  waveform?: string;
  freq?: number;
  stats?: Stats;
  loudness?: Loudness;
  spectrum?: Spectral;
}

interface Coeffs {
  b0?: number;
  b1?: number;
  b2?: number;
  a1?: number;
  a2?: number;
}

interface Response {
  at_cutoff_db?: number;
  at_signal_freq_db?: number;
}

interface FilterResult {
  ok: boolean;
  error?: string;
  filter?: string;
  cutoff_hz?: number;
  signal_freq_hz?: number;
  coeffs?: Coeffs;
  response?: Response;
  before?: Stats;
  after?: Stats;
}

interface AppliedParam {
  id?: string;
  value?: number;
  effective?: number;
}

interface PluginMeta {
  id?: string;
  name?: string;
  category?: string;
}

interface PluginRun {
  ok: boolean;
  error?: string;
  plugin?: PluginMeta;
  applied_params?: AppliedParam[];
  rejected_params?: string[];
  latency_samples?: number;
  tail_samples?: number;
  gain_reduction_db?: number;
  before?: Stats;
  after?: Stats;
}

interface PluginEntry {
  id: string;
  name: string;
  short_name: string;
  category: string;
}

interface PluginsResult {
  ok: boolean;
  count?: number;
  plugins?: PluginEntry[];
}

interface PitchResult {
  ok: boolean;
  error?: string;
  semitones?: number;
  input_freq_hz?: number;
  output_frames?: number;
  before?: Stats;
  after?: Stats;
  spectrum?: Spectral;
}

interface NormalizeResult {
  ok: boolean;
  error?: string;
  target_db?: number;
  before?: Stats;
  after?: Stats;
}

function f1(v: number | undefined): string {
  if (v === undefined) {
    return '?';
  }
  return v.toFixed(1);
}

function f2(v: number | undefined): string {
  if (v === undefined) {
    return '?';
  }
  return v.toFixed(2);
}

@Entry
@Component
struct Index {
  @State versionLine: string = '';
  @State waveIdx: number = 0;
  @State waveLabel: string = 'Waveform: Sine';
  @State freqText: string = '440';
  @State levelText: string = '-6';
  @State framesText: string = '48000';
  @State analyzeOut: string = '';
  @State normalizeOut: string = '';
  @State targetDb: string = '-1';

  @State filterIdx: number = 0;
  @State filterLabel: string = 'Filter: LowPass';
  @State cutoffText: string = '500';
  @State qText: string = '0.707';
  @State gainText: string = '0';
  @State filterOut: string = '';

  @State pluginId: string = 'compressor';
  @State pluginParams: string = 'threshold=-24,ratio=8';
  @State pluginOut: string = '';
  @State pluginListOut: string = '';

  @State semitonesText: string = '12';
  @State pitchOut: string = '';

  aboutToAppear(): void {
    try {
      const info = JSON.parse(snd.version()) as VersionInfo;
      this.versionLine = `${info.bridge} ${info.version} · upstream ${info.upstream} · ${info.plugin_count} DSP plugins`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
    this.analyze();
    this.applyFilter();
  }

  freq(): number {
    const v = Number.parseFloat(this.freqText);
    return isNaN(v) ? 440 : v;
  }

  level(): number {
    const v = Number.parseFloat(this.levelText);
    return isNaN(v) ? -6 : v;
  }

  frames(): number {
    const v = Number.parseInt(this.framesText);
    if (isNaN(v)) {
      return 48000;
    }
    return Math.max(256, Math.min(v, 240000));
  }

  cycleWave(): void {
    this.waveIdx = (this.waveIdx + 1) % WAVES.length;
    this.waveLabel = 'Waveform: ' + WAVES[this.waveIdx];
  }

  cycleFilter(): void {
    this.filterIdx = (this.filterIdx + 1) % FILTERS.length;
    this.filterLabel = 'Filter: ' + FILTERS[this.filterIdx];
  }

  analyze(): void {
    try {
      const r = JSON.parse(snd.analyze(this.waveIdx, this.freq(), this.level(), 48000, this.frames())) as AnalyzeResult;
      if (!r.ok) {
        this.analyzeOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const s: Stats = r.stats ?? {};
      const l: Loudness = r.loudness ?? {};
      const sp: Spectral = r.spectrum ?? {};
      this.analyzeOut =
        `${r.waveform} @ ${f1(r.freq)} Hz, ${s.frames} frames @ 48 kHz\n` +
        `peak=${f2(s.peak_db)} dBFS, rms=${f2(s.rms_db)} dB, crest=${f2(s.crest_db)} dB, clipped=${s.clipped}\n` +
        `LUFS integrated=${f2(l.integrated_lufs)}, short-term=${f2(l.short_term_lufs)}, true peak=${f2(l.true_peak_db)} dBTP\n` +
        `zero crossings=${s.zero_crossings}, DC offset=${s.dc_offset}\n` +
        `FFT(${sp.fft_size}) peak=${f1(sp.peak_hz)} Hz @ ${f2(sp.peak_db)} dB, centroid=${f1(sp.centroid_hz)} Hz`;
    } catch (e) {
      this.analyzeOut = 'NAPI call failed';
    }
  }

  normalize(): void {
    try {
      const target = Number.parseFloat(this.targetDb);
      const r = JSON.parse(snd.normalize(this.waveIdx, this.freq(), this.level(), 48000, this.frames(), isNaN(target) ? -1 : target)) as NormalizeResult;
      if (!r.ok) {
        this.normalizeOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const b: Stats = r.before ?? {};
      const a: Stats = r.after ?? {};
      this.normalizeOut = `normalize → ${f1(r.target_db)} dBFS: peak ${f2(b.peak_db)} → ${f2(a.peak_db)} dBFS, rms ${f2(b.rms_db)} → ${f2(a.rms_db)} dB`;
    } catch (e) {
      this.normalizeOut = 'NAPI call failed';
    }
  }

  applyFilter(): void {
    try {
      const cutoff = Number.parseFloat(this.cutoffText);
      const q = Number.parseFloat(this.qText);
      const gain = Number.parseFloat(this.gainText);
      const r = JSON.parse(snd.applyFilter(
        this.waveIdx, this.freq(), this.level(), 48000, this.frames(), this.filterIdx,
        isNaN(cutoff) ? 1000 : cutoff, isNaN(q) ? 0.707 : q, isNaN(gain) ? 0 : gain)) as FilterResult;
      if (!r.ok) {
        this.filterOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const c: Coeffs = r.coeffs ?? {};
      const resp: Response = r.response ?? {};
      const b: Stats = r.before ?? {};
      const a: Stats = r.after ?? {};
      this.filterOut =
        `${r.filter} @ ${f1(r.cutoff_hz)} Hz on ${f1(r.signal_freq_hz)} Hz signal\n` +
        `|H| at cutoff=${f2(resp.at_cutoff_db)} dB, at signal=${f2(resp.at_signal_freq_db)} dB\n` +
        `coeffs b0=${f2(c.b0)} b1=${f2(c.b1)} b2=${f2(c.b2)} a1=${f2(c.a1)} a2=${f2(c.a2)}\n` +
        `rms ${f2(b.rms_db)} → ${f2(a.rms_db)} dB, peak ${f2(b.peak_db)} → ${f2(a.peak_db)} dBFS`;
    } catch (e) {
      this.filterOut = 'NAPI call failed';
    }
  }

  runPlugin(): void {
    try {
      const r = JSON.parse(snd.runPlugin(
        this.waveIdx, this.freq(), this.level(), 48000, this.frames(), this.pluginId, this.pluginParams)) as PluginRun;
      if (!r.ok) {
        this.pluginOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const p: PluginMeta = r.plugin ?? {};
      const b: Stats = r.before ?? {};
      const a: Stats = r.after ?? {};
      const applied: AppliedParam[] = r.applied_params ?? [];
      const rejected: string[] = r.rejected_params ?? [];
      const params: string[] = [];
      for (const ap of applied) {
        params.push(`${ap.id}=${ap.value} (eff ${ap.effective})`);
      }
      this.pluginOut =
        `[${p.category}] ${p.name} (${p.id})\n` +
        `applied: ${params.length > 0 ? params.join(', ') : 'none'}\n` +
        `rejected: ${rejected.length > 0 ? rejected.join(', ') : 'none'}\n` +
        `latency=${r.latency_samples} samples, tail=${r.tail_samples} samples, gain reduction=${f2(r.gain_reduction_db)} dB\n` +
        `peak ${f2(b.peak_db)} → ${f2(a.peak_db)} dBFS, rms ${f2(b.rms_db)} → ${f2(a.rms_db)} dB`;
    } catch (e) {
      this.pluginOut = 'NAPI call failed';
    }
  }

  listPlugins(): void {
    try {
      const r = JSON.parse(snd.plugins()) as PluginsResult;
      const list: PluginEntry[] = r.plugins ?? [];
      const ids: string[] = [];
      for (const p of list) {
        ids.push(`${p.id} [${p.category}]`);
      }
      this.pluginListOut = `${r.count ?? ids.length} built-in plugins: ` + ids.join(' · ');
    } catch (e) {
      this.pluginListOut = 'plugin list failed';
    }
  }

  pitchShift(): void {
    try {
      const st = Number.parseFloat(this.semitonesText);
      const r = JSON.parse(snd.pitchShift(this.waveIdx, this.freq(), this.level(), 48000, this.frames(), isNaN(st) ? 12 : st)) as PitchResult;
      if (!r.ok) {
        this.pitchOut = 'error: ' + (r.error ?? '?');
        return;
      }
      const sp: Spectral = r.spectrum ?? {};
      const b: Stats = r.before ?? {};
      const a: Stats = r.after ?? {};
      this.pitchOut =
        `pitch shift ${f1(r.semitones)} st on ${f1(r.input_freq_hz)} Hz → ${r.output_frames} frames\n` +
        `spectral peak now ${f1(sp.peak_hz)} Hz, peak ${f2(b.peak_db)} → ${f2(a.peak_db)} dBFS`;
    } catch (e) {
      this.pitchOut = 'NAPI call failed';
    }
  }

  build() {
    Scroll() {
      Column({ space: 8 }) {
        Text('SoundCraft Core')
          .fontSize(26)
          .fontWeight(FontWeight.Bold)
          .width('100%')
        Text(this.versionLine)
          .fontSize(11)
          .fontColor('#555555')
          .width('100%')

        Text('Signal generator + LUFS / FFT analysis · soundcraft-dsp offline')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        Row({ space: 8 }) {
          Button(this.waveLabel).onClick(() => { this.cycleWave(); })
          TextInput({ text: this.freqText, placeholder: 'Hz' })
            .width(80)
            .fontSize(14)
            .onChange((v: string) => { this.freqText = v; })
          TextInput({ text: this.levelText, placeholder: 'dBFS' })
            .width(76)
            .fontSize(14)
            .onChange((v: string) => { this.levelText = v; })
        }
        Row({ space: 8 }) {
          TextInput({ text: this.framesText, placeholder: 'frames' })
            .width(100)
            .fontSize(14)
            .onChange((v: string) => { this.framesText = v; })
          Button('Generate + analyze').onClick(() => { this.analyze(); })
        }
        Text(this.analyzeOut).fontSize(13).width('100%')
        Row({ space: 8 }) {
          TextInput({ text: this.targetDb, placeholder: 'target dBFS' })
            .width(100)
            .fontSize(14)
            .onChange((v: string) => { this.targetDb = v; })
          Button('Normalize').backgroundColor('#6b7280').onClick(() => { this.normalize(); })
        }
        Text(this.normalizeOut).fontSize(13).width('100%')

        Text('Biquad filter · biquad::Biquad (RBJ cookbook)')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        Row({ space: 6 }) {
          Button(this.filterLabel).onClick(() => { this.cycleFilter(); })
          TextInput({ text: this.cutoffText, placeholder: 'cutoff' })
            .width(74)
            .fontSize(14)
            .onChange((v: string) => { this.cutoffText = v; })
        }
        Row({ space: 6 }) {
          TextInput({ text: this.qText, placeholder: 'Q' })
            .width(74)
            .fontSize(14)
            .onChange((v: string) => { this.qText = v; })
          TextInput({ text: this.gainText, placeholder: 'gain dB' })
            .width(74)
            .fontSize(14)
            .onChange((v: string) => { this.gainText = v; })
          Button('Apply filter').onClick(() => { this.applyFilter(); })
        }
        Text(this.filterOut).fontSize(13).width('100%')

        Text('Offline plugin chain · plugin registry + apply_plugin')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        TextInput({ text: this.pluginId, placeholder: 'plugin id, e.g. eq_7band' })
          .fontSize(14)
          .onChange((v: string) => { this.pluginId = v; })
        TextInput({ text: this.pluginParams, placeholder: 'param=value,param=value' })
          .fontSize(14)
          .onChange((v: string) => { this.pluginParams = v; })
        Row({ space: 8 }) {
          Button('Run plugin').onClick(() => { this.runPlugin(); })
          Button('List plugins').backgroundColor('#6b7280').onClick(() => { this.listPlugins(); })
        }
        Text(this.pluginOut).fontSize(13).width('100%')
        if (this.pluginListOut.length > 0) {
          Text(this.pluginListOut).fontSize(11).fontColor('#444444').width('100%')
        }

        Text('Pitch shift · offline::pitch_shift (WSOLA)')
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          .width('100%')
        Row({ space: 8 }) {
          TextInput({ text: this.semitonesText, placeholder: 'semitones' })
            .width(100)
            .fontSize(14)
            .onChange((v: string) => { this.semitonesText = v; })
          Button('Pitch shift').onClick(() => { this.pitchShift(); })
        }
        Text(this.pitchOut).fontSize(13).width('100%')
      }
      .padding(16)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#ffffff')
  }
}
