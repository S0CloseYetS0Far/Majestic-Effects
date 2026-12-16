@echo off
rem Updates Majestic VFX (in the mode it is installed in, no questions) and then starts EffectCraft.
rem Use it instead of the EffectCraft shortcut and Majestic VFX is always the latest build.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Update -Launch %*
