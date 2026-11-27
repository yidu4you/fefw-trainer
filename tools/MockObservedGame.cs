// Test fixture only. Not a game. SPDX-License-Identifier: GPL-3.0-only
using System;using System.Runtime.InteropServices;using System.Diagnostics;
class MockGame{
 [DllImport("kernel32.dll")]static extern IntPtr VirtualAlloc(IntPtr a,UIntPtr size,uint type,uint protect);
 static int Main(){var ptr=VirtualAlloc(new IntPtr(0x7800000000L),(UIntPtr)65536,0x3000,4);if(ptr==IntPtr.Zero)return 1;
 Marshal.Copy(System.Text.Encoding.ASCII.GetBytes("TRNRMOCK"),0,ptr,8);byte[] b={20,90,20,90,50,0,0,0,25,0,18,0,9,0,13,0,7,0,8,0,12,0,15,0,14,0,0,0,0,0,1,0,55,0,0,0,0,0,31,0,0,0,0,0,238,11,0,0};Marshal.Copy(b,0,new IntPtr(0x7800000100L),48);Console.WriteLine(Process.GetCurrentProcess().Id);Console.ReadLine();return 0;
 }
}
