use std::path::Path;

fn main() {
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<gresources>
  <gresource prefix=\"/net/dunevent/MachinesVsMachines\">
    <file>style.css</file>
    <file alias=\"icons/scalable/apps/net.dunevent.MachinesVsMachines.svg\">icons/hicolor/scalable/apps/net.dunevent.MachinesVsMachines.svg</file>
  </gresource>
</gresources>
";
    let out = std::env::var("OUT_DIR").unwrap();
    let xml_path = Path::new(&out).join("mvm.gresource.xml");
    std::fs::write(&xml_path, xml).unwrap();
    println!("cargo:rerun-if-changed=data/style.css");
    println!("cargo:rerun-if-changed=data/icons");
    glib_build_tools::compile_resources(&["data"], xml_path.to_str().unwrap(), "mvm.gresource");
}
