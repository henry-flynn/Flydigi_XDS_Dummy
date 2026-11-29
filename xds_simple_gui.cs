using System;
using System.IO;
using System.Media;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;

class XdsSimpleGui : Form
{
    [DllImport("d3d11.dll", CallingConvention = CallingConvention.StdCall)]
    static extern int D3D11CreateDeviceAndSwapChain(
        IntPtr pAdapter, int DriverType, IntPtr Software, uint Flags,
        IntPtr pFeatureLevels, uint FeatureLevels, uint SDKVersion,
        ref SwapChainDesc pSwapChainDesc, out IntPtr ppSwapChain,
        out IntPtr ppDevice, out int pFeatureLevel, out IntPtr ppImmediateContext);

    [DllImport("xinput1_4.dll")]
    static extern uint XInputGetState(uint dwUserIndex, byte[] pState);

    [StructLayout(LayoutKind.Sequential)]
    struct SwapChainDesc
    {
        public uint Width, Height, RefreshNum, RefreshDen, Format, Scanline, Scaling;
        public uint SampleCount, SampleQuality;
        public uint BufferUsage, BufferCount;
        public IntPtr OutputWindow;
        public int Windowed, SwapEffect;
        public uint Flags;
    }

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    delegate int PresentDelegate(IntPtr pSwapChain, uint SyncInterval, uint Flags);

    private IntPtr _swapChain = IntPtr.Zero;
    private IntPtr _device = IntPtr.Zero;
    private IntPtr _context = IntPtr.Zero;
    private PresentDelegate _present;
    private SoundPlayer _silentPlayer;
    private Timer _heartbeatTimer;
    private byte[] _xinputBuf = new byte[16];
    private Panel _renderAnchor;

    public XdsSimpleGui()
    {
        this.Text = "XDS Host (请勿最小化，直接留在后台)";
        this.Size = new Size(310, 140);
        this.FormBorderStyle = FormBorderStyle.FixedSingle;
        this.MaximizeBox = false;
        this.MinimizeBox = false; // 禁用最小化按钮，防止误触挂起 DXGI
        this.TopMost = false;     // 不置顶，让全屏游戏自然覆盖
        this.StartPosition = FormStartPosition.CenterScreen;
        this.BackColor = Color.FromArgb(30, 30, 34);
        this.ForeColor = Color.White;
        this.Icon = SystemIcons.Shield;

        _renderAnchor = new Panel { Size = new Size(1, 1), Location = new Point(0, 0) };
        this.Controls.Add(_renderAnchor);

        var lblStatus = new Label
        {
            Text = "● XDS 虚拟手柄已激活 (0% 占用)\n直接启动游戏覆盖此窗口即可，切勿最小化",
            ForeColor = Color.FromArgb(76, 209, 55),
            Font = new Font("Microsoft YaHei UI", 9F, FontStyle.Bold),
            Location = new Point(18, 16),
            Size = new Size(270, 40)
        };
        this.Controls.Add(lblStatus);

        var btnExit = new Button
        {
            Text = "退出并卸载虚拟手柄",
            Location = new Point(18, 62),
            Size = new Size(258, 32),
            FlatStyle = FlatStyle.Flat,
            BackColor = Color.FromArgb(192, 57, 43),
            ForeColor = Color.White,
            Font = new Font("Microsoft YaHei UI", 9F, FontStyle.Bold),
            Cursor = Cursors.Hand
        };
        btnExit.Click += delegate { this.Close(); };
        this.Controls.Add(btnExit);
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        try { XInputGetState(0, _xinputBuf); } catch { }
        StartSilentAudioStream();
        InitD3D11SwapChain(_renderAnchor.Handle);

        _heartbeatTimer = new Timer { Interval = 500 };
        _heartbeatTimer.Tick += delegate
        {
            if (_swapChain != IntPtr.Zero && _present != null)
                _present(_swapChain, 1, 0);
            try { XInputGetState(0, _xinputBuf); } catch { }
        };
        _heartbeatTimer.Start();
    }

    protected override void OnFormClosed(FormClosedEventArgs e)
    {
        if (_heartbeatTimer != null) _heartbeatTimer.Stop();
        if (_silentPlayer != null) _silentPlayer.Stop();
        if (_swapChain != IntPtr.Zero) Marshal.Release(_swapChain);
        if (_context != IntPtr.Zero) Marshal.Release(_context);
        if (_device != IntPtr.Zero) Marshal.Release(_device);
        base.OnFormClosed(e);
    }

    private void InitD3D11SwapChain(IntPtr targetHwnd)
    {
        var desc = new SwapChainDesc
        {
            Width = 1, Height = 1, RefreshNum = 60, RefreshDen = 1,
            Format = 28, SampleCount = 1, BufferUsage = 32, BufferCount = 1,
            OutputWindow = targetHwnd, Windowed = 1, SwapEffect = 0
        };
        int fl;
        if (D3D11CreateDeviceAndSwapChain(IntPtr.Zero, 1, IntPtr.Zero, 0, IntPtr.Zero, 0, 7,
            ref desc, out _swapChain, out _device, out fl, out _context) == 0 && _swapChain != IntPtr.Zero)
        {
            IntPtr vtable = Marshal.ReadIntPtr(_swapChain);
            IntPtr presentPtr = Marshal.ReadIntPtr(vtable, 8 * IntPtr.Size);
            _present = (PresentDelegate)Marshal.GetDelegateForFunctionPointer(presentPtr, typeof(PresentDelegate));
        }
    }

    private void StartSilentAudioStream()
    {
        byte[] wav = new byte[8044];
        byte[] header = new byte[] {
            0x52,0x49,0x46,0x46, 0x64,0x1F,0x00,0x00, 0x57,0x41,0x56,0x45,
            0x66,0x6D,0x74,0x20, 0x10,0x00,0x00,0x00, 0x01,0x00,0x01,0x00,
            0x40,0x1F,0x00,0x00, 0x40,0x1F,0x00,0x00, 0x01,0x00,0x08,0x00,
            0x64,0x61,0x74,0x61, 0x40,0x1F,0x00,0x00
        };
        Buffer.BlockCopy(header, 0, wav, 0, 44);
        for (int i = 44; i < wav.Length; i++) wav[i] = 128;
        _silentPlayer = new SoundPlayer(new MemoryStream(wav));
        _silentPlayer.PlayLooping();
    }

    [STAThread]
    static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new XdsSimpleGui());
    }
}
