// Test fixture only. Not a game. SPDX-License-Identifier: GPL-3.0-only
using System;using System.Runtime.InteropServices;using System.Diagnostics;
class MockGame{
 [DllImport("kernel32.dll")]static extern IntPtr VirtualAlloc(IntPtr a,UIntPtr size,uint type,uint protect);
 static int Main(){var ptr=VirtualAlloc(new IntPtr(0x7800000000L),(UIntPtr)65536,0x3000,4);if(ptr==IntPtr.Zero)return 1;
 Marshal.Copy(System.Text.Encoding.ASCII.GetBytes("TRNRMOCK"),0,ptr,8);byte[] b=new byte[48];byte[] growth={35,20,5,5,20};Array.Copy(growth,b,5);b[8]=80;b[32]=30;b[38]=17;Array.Copy(BitConverter.GetBytes(1626U),0,b,44,4);Marshal.Copy(b,0,new IntPtr(0x7800000100L),48);Console.WriteLine(Process.GetCurrentProcess().Id);Console.ReadLine();return 0;
 }
}
