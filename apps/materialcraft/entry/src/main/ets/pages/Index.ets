import core from 'libmaterialcraft.so';

interface VersionInfo {
  ok: boolean;
  bridge: string;
  version: string;
  upstream_tag: string;
  upstream_commit: string;
}

@Entry
@Component
struct Index {
  @State versionLine: string = 'loading';

  aboutToAppear(): void {
    try {
      const v = JSON.parse(core.version()) as VersionInfo;
      this.versionLine = `${v.bridge} ${v.version} · upstream ${v.upstream_tag} (${v.upstream_commit})`;
    } catch (e) {
      this.versionLine = 'version query failed';
    }
  }

  build() {
    Column({ space: 8 }) {
      Text('materialcraft').fontSize(24).fontWeight(FontWeight.Bold)
      Text(this.versionLine).fontSize(11).fontColor('#555555').width('100%')
    }.padding(16).width('100%')
  }
}
