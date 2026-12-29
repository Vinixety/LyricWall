#!/usr/bin/env python3
"""Packs the trained net into assets/ears.bin: big tables as 8-bit numbers with one scale
per row, the rest as plain 32-bit numbers. src/ears.rs reads them in the same order.

    python pack.py weights.npz ../../assets/ears.bin"""
import sys
import numpy as np

W = np.load(sys.argv[1])
out = open(sys.argv[2], 'wb')


def plain(name):
    out.write(W[name].astype('<f4').tobytes())


def table(a):
    scale = np.maximum(np.abs(a).max(1), 1e-9) / 127
    out.write(scale.astype('<f4').tobytes())
    out.write(np.round(a / scale[:, None]).astype('i1').tobytes())


for n in ('cnn_layers.0', 'rescnn_layers.0.layer_norm1.layer_norm', 'rescnn_layers.0.cnn1', 'rescnn_layers.0.layer_norm2.layer_norm', 'rescnn_layers.0.cnn2'):
    plain(n + '.weight')
    plain(n + '.bias')
table(W['fully_connected.weight'])
plain('fully_connected.bias')
for suf in ('', '_reverse'):
    p = 'bilstm.0.BiLSTM.'
    table(W[p + 'weight_ih_l0' + suf])
    table(W[p + 'weight_hh_l0' + suf])
    out.write((W[p + 'bias_ih_l0' + suf] + W[p + 'bias_hh_l0' + suf]).astype('<f4').tobytes())
# The other two layers never look at another moment, so only three of their four parts count.
for l in '12':
    for suf in ('', '_reverse'):
        p = f'bilstm.{l}.BiLSTM.'
        keep = np.r_[0:256, 512:1024]
        table(W[p + 'weight_ih_l0' + suf][keep])
        out.write((W[p + 'bias_ih_l0' + suf] + W[p + 'bias_hh_l0' + suf])[keep].astype('<f4').tobytes())
table(W['classifier.0.weight'])
plain('classifier.0.bias')
print(out.tell(), 'bytes')
