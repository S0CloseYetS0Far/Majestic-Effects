@echo off
rem Double-click to remove the Majestic VFX effects, helper and presets from EffectCraft.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Uninstall %*
