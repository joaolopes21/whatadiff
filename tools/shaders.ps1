# Compiles GPUI's Direct3D shaders into the .cso files that a Windows release
# build embeds. GPUI's build script runs fxc.exe for this, which comes only
# with the Windows SDK. fxc.exe is a front end to d3dcompiler_47.dll, which
# every Windows has, so this calls the DLL the same way: the same entry points,
# profiles and /O3 as gpui_d3d11's build.rs.
param([Parameter(Mandatory)][string]$Source, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Runtime.InteropServices;
[ComImport, Guid("8BA5FB08-5195-40e2-AC58-0D989C3A0102"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ID3DBlob { [PreserveSig] IntPtr GetBufferPointer(); [PreserveSig] UIntPtr GetBufferSize(); }
public static class Fxc {
  [DllImport("d3dcompiler_47.dll", CharSet = CharSet.Ansi)]
  static extern int D3DCompile(byte[] src, UIntPtr size, string name, IntPtr defines, IntPtr include,
    string entry, string target, uint flags1, uint flags2, out ID3DBlob code, out ID3DBlob errors);
  static byte[] Bytes(ID3DBlob blob) {
    var bytes = new byte[(int)blob.GetBufferSize()];
    Marshal.Copy(blob.GetBufferPointer(), bytes, 0, bytes.Length);
    return bytes;
  }
  public static byte[] Compile(byte[] src, string name, string entry, string target) {
    const uint OptimizationLevel3 = 1 << 15;
    ID3DBlob code, errors;
    int hr = D3DCompile(src, (UIntPtr)src.Length, name, IntPtr.Zero, IntPtr.Zero, entry, target, OptimizationLevel3, 0, out code, out errors);
    if (hr < 0) throw new Exception(entry + ": " + (errors == null ? "HRESULT " + hr : System.Text.Encoding.ASCII.GetString(Bytes(errors))));
    return Bytes(code);
  }
}
"@
$src = [IO.File]::ReadAllBytes($Source)
New-Item -ItemType Directory -Force -Path $Out | Out-Null
foreach ($module in 'quad', 'opaque_quad', 'shadow', 'path_tile', 'underline', 'monochrome_sprite', 'subpixel_sprite', 'polychrome_sprite') {
  foreach ($stage in @(@('vertex', 'vs'), @('fragment', 'ps'))) {
    $cso = [Fxc]::Compile($src, $Source, "$($module)_$($stage[0])", "$($stage[1])_4_1")
    [IO.File]::WriteAllBytes((Join-Path $Out "$($module)_$($stage[1]).cso"), $cso)
  }
}
