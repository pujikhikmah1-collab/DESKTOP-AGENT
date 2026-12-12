#!/usr/bin/env python3
import sys, os
os.execv("/opt/floworkos/bin/flowork-cyber-wing", ["flowork-cyber-wing"] + sys.argv[1:])
