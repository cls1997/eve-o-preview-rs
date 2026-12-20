param([int]$Count=4, [int]$Seconds=900)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Windows.Forms;
public class SimWindow: Form {
  public int Number;
  public int Frame;
  protected override bool ShowWithoutActivation {get {return true;}}
  public SimWindow(int n) {
    Number=n;
    Text="EVE - Sim "+n;
    FormBorderStyle=FormBorderStyle.None;
    ShowInTaskbar=true;
    StartPosition=FormStartPosition.Manual;
    Bounds=new Rectangle(0,0,2560,1440);
    DoubleBuffered=true;
  }
  protected override void OnPaint(PaintEventArgs e){
    var g=e.Graphics;
    g.Clear(Color.FromArgb(12,26,35+Number*20));
    for(int i=0;i<Width;i+=10)g.DrawLine(Pens.White,i,0,i,i%100==0?40:12);
    using(var font=new Font("Consolas",24))
      g.DrawString(Text+"   "+Frame+"   "+DateTime.UtcNow.ToString("HH:mm:ss.fff"),font,Brushes.White,10,50);
    g.FillRectangle(Brushes.Turquoise,(Frame*10)%1800,120,200,200);
    g.FillRectangle(Frame%2==0?Brushes.Orange:Brushes.LimeGreen,640,720,320,180);
    g.FillRectangle(Brushes.Red,0,0,1,1);
  }
}
'@
$windows=1..$Count | ForEach-Object { $w=[SimWindow]::new($_); $w.Show(); $w.SendToBack(); $w }
$timer=[Diagnostics.Stopwatch]::StartNew()
try {
 while($timer.Elapsed.TotalSeconds -lt $Seconds){
   foreach($w in $windows){$w.Frame++; $w.Invalidate()}
   [Windows.Forms.Application]::DoEvents()
   Start-Sleep -Milliseconds 32
 }
} finally {foreach($w in $windows){$w.Dispose()}}
