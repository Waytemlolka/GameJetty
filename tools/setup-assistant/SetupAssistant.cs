// Optional, interactive check for a single published installer. No downloads or background service.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32.SafeHandles;

[assembly: System.Reflection.AssemblyTitle("GameJetty Setup Check")]
[assembly: System.Reflection.AssemblyProduct("GameJetty")]
[assembly: System.Reflection.AssemblyCopyright("Copyright (c) 2026 Waytemlolka")]

public static class SetupAssistant
{
    const string Title = "GameJetty " + Release.Version;
    const string Stem = "GameJetty-v" + Release.Version + "-Setup";
    const string Name = Stem + ".exe";

    static string T(string ru, string en)
    {
        return CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "ru" ? ru : en;
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern int SHGetKnownFolderPath(ref Guid folder, uint flags, IntPtr user, out IntPtr result);

    static string Downloads()
    {
        var id = new Guid("374DE290-123F-4565-9164-39C4925E467B");
        IntPtr ptr;
        int hr = SHGetKnownFolderPath(ref id, 0x4000 /* DONT_VERIFY */, IntPtr.Zero, out ptr);
        try { return hr == 0 ? Marshal.PtrToStringUni(ptr) : null; }
        finally { Marshal.FreeCoTaskMem(ptr); }
    }

    static bool Local(string path)
    {
        if (String.IsNullOrEmpty(path) || !Regex.IsMatch(path, @"^[A-Za-z]:\\") ||
            path.IndexOf(':', 2) != -1 || path != Path.GetFullPath(path)) return false;
        var type = new DriveInfo(path.Substring(0, 3)).DriveType;
        return type == DriveType.Fixed || type == DriveType.Removable;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFile(string path, uint access, FileShare share,
        IntPtr security, FileMode mode, uint flags, IntPtr template);

    // Reject directory links and prevent replacing an ancestor between verification and launch.
    static bool PinFolder(string folder, Stack<SafeFileHandle> handles)
    {
        if (!Local(folder)) return false;
        string dir = Path.GetPathRoot(folder);
        foreach (string component in folder.Substring(dir.Length).Split('\\'))
        {
            if (component.Length == 0) continue;
            dir = Path.Combine(dir, component);
            var handle = CreateFile(dir, 0, FileShare.ReadWrite, IntPtr.Zero, FileMode.Open,
                0x02000000 | 0x00200000 /* BACKUP_SEMANTICS | OPEN_REPARSE_POINT */, IntPtr.Zero);
            handles.Push(handle);
            if (handle.IsInvalid || (File.GetAttributes(dir) & FileAttributes.ReparsePoint) != 0)
                return false;
        }
        return true;
    }

    static string Candidate(string dir)
    {
        var handles = new Stack<SafeFileHandle>();
        try
        {
            if (!PinFolder(dir, handles)) return null;
            string path = Path.Combine(dir, Name);
            return File.Exists(path) ? path : null;
        }
        finally { foreach (var handle in handles) handle.Dispose(); }
    }

    static string SelectSetup()
    {
        string path = Candidate(AppDomain.CurrentDomain.BaseDirectory) ?? Candidate(Downloads());
        if (path != null) return path;
        using (var picker = new OpenFileDialog()) {
            picker.Title = T("Выберите установщик ", "Select the installer ") + Name;
            picker.Filter = Name + "|" + Stem + "*.exe";
            picker.RestoreDirectory = true;
            picker.DereferenceLinks = false;
            return picker.ShowDialog() == DialogResult.OK ? picker.FileName : null;
        }
    }

    public static int Check(string path, Func<string, bool> confirm, Func<ProcessStartInfo, int> start)
    {
        if (!Local(path)) return 2;
        string file = Path.GetFileName(path);
        if (!Regex.IsMatch(file, "^" + Regex.Escape(Stem) + @"(?: \([0-9]+\))?\.exe\z",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)) return 2;
        string folder = Path.GetDirectoryName(path);
        var handles = new Stack<SafeFileHandle>();
        try {
            if (!PinFolder(folder, handles)) return 2;
            using (var handle = CreateFile(path, 0x80000000 /* GENERIC_READ */, FileShare.Read,
                IntPtr.Zero, FileMode.Open, 0x00200000 /* OPEN_REPARSE_POINT */, IntPtr.Zero))
            {
                if (handle.IsInvalid || (File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                    return 2;
                using (var stream = new FileStream(handle, FileAccess.Read))
                using (var sha = SHA256.Create()) {
                    if (BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "") != Release.Sha256)
                        return 2;
                    if (!confirm(file)) return 0;
                    return start(new ProcessStartInfo(path) { UseShellExecute = true, WorkingDirectory = folder });
                }
            }
        }
        finally { foreach (var handle in handles) handle.Dispose(); }
    }

    static bool Confirm(string file)
    {
        string prompt = T("Контрольная сумма SHA-256 совпала. Открыть мастер установки?",
                          "The SHA-256 checksum matches. Open the setup wizard?");
        return MessageBox.Show(file + "\n\n" + prompt, Title, MessageBoxButtons.YesNo,
            MessageBoxIcon.Question, MessageBoxDefaultButton.Button2) == DialogResult.Yes;
    }

    static int Report(string code, string text)
    {
        MessageBox.Show(text + "\n\nGJ-CHECK " + code, Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        return 1;
    }

    static int Start(ProcessStartInfo info)
    {
        using (var process = Process.Start(info))
        {
            if (process == null) return Report("no-process", T("Windows не вернула процесс установки.",
                "Windows did not return a setup process."));
            for (int i = 0; i < 60; ++i) {
                process.Refresh();
                if (process.HasExited)
                    return Report("exit=0x" + process.ExitCode.ToString("X8"),
                        T("Установщик завершился до появления окна.", "Setup exited before a window was detected."));
                if (process.MainWindowHandle != IntPtr.Zero &&
                    process.MainWindowTitle.IndexOf("GameJetty", StringComparison.OrdinalIgnoreCase) >= 0)
                    return 0;
                Thread.Sleep(200);
            }
            return Report("running-no-window", T("Установщик запущен. Проверьте панель задач.",
                "Setup is still running. Check the taskbar."));
        }
    }

    [STAThread]
    static int Main()
    {
        try {
            string path = SelectSetup();
            if (path == null) return 0;
            int status = Check(path, Confirm, Start);
            if (status != 2) return status;
            return Report("not-verified", T(
                "Не удалось подтвердить файл. Запуск отменён. Нужен локальный установщик из этого выпуска.",
                "File verification failed. Nothing was started. Use a local installer from this release.") + "\n" + Name);
        }
        catch (Win32Exception error) {
            return Report("win32=" + error.NativeErrorCode, T(
                "Windows не смогла открыть установщик или запуск отменён.",
                "Windows could not open setup or the request was cancelled."));
        }
        catch (Exception error) {
            return Report("error=0x" + error.HResult.ToString("X8"),
                T("Не удалось проверить установщик.", "Unable to check setup."));
        }
    }
}
