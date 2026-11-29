@echo off
rem Start Menu "Stellar": make sure Steam has debugging on, then run Stellar
rem with the control panel. Closing this window stops Stellar and removes
rem everything it injected.
title Stellar
"%~dp0stellar.exe" launch --restart
"%~dp0stellar.exe" run --panel --open
if errorlevel 1 (
  echo.
  echo Stellar stopped with an error. "stellar doctor" in a terminal explains each step.
  pause
)
