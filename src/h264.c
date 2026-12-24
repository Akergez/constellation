#include <libavcodec/avcodec.h>
#include <libavutil/error.h>
#include <libavutil/frame.h>
#include <libavutil/pixfmt.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    AVCodecContext *ctx;
    AVPacket *pkt;
    AVFrame *frame;
    AVFrame *tmp;
} ConstellationH264;

static void set_err(char *err, size_t len, const char *prefix, int code) {
    if (!err || len == 0) return;
    if (code < 0) {
        char buf[128];
        av_strerror(code, buf, sizeof buf);
        snprintf(err, len, "%s: %s", prefix, buf);
    } else {
        snprintf(err, len, "%s", prefix);
    }
}

ConstellationH264 *constellation_h264_new(char *err, size_t err_len) {
    const AVCodec *codec = avcodec_find_decoder(AV_CODEC_ID_H264);
    if (!codec) {
        set_err(err, err_len, "FFmpeg H.264 decoder not available", 0);
        return NULL;
    }
    ConstellationH264 *d = calloc(1, sizeof *d);
    if (!d) {
        set_err(err, err_len, "Out of memory allocating H.264 decoder", 0);
        return NULL;
    }
    d->ctx = avcodec_alloc_context3(codec);
    d->pkt = av_packet_alloc();
    d->frame = av_frame_alloc();
    d->tmp = av_frame_alloc();
    if (!d->ctx || !d->pkt || !d->frame || !d->tmp) {
        set_err(err, err_len, "Out of memory allocating FFmpeg context", 0);
        av_frame_free(&d->tmp);
        av_frame_free(&d->frame);
        av_packet_free(&d->pkt);
        avcodec_free_context(&d->ctx);
        free(d);
        return NULL;
    }
    d->ctx->thread_count = 1;
    d->ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
    d->ctx->flags2 |= AV_CODEC_FLAG2_FAST;
    int r = avcodec_open2(d->ctx, codec, NULL);
    if (r < 0) {
        set_err(err, err_len, "Failed to open FFmpeg H.264 decoder", r);
        av_frame_free(&d->tmp);
        av_frame_free(&d->frame);
        av_packet_free(&d->pkt);
        avcodec_free_context(&d->ctx);
        free(d);
        return NULL;
    }
    return d;
}

void constellation_h264_free(ConstellationH264 *d) {
    if (!d) return;
    av_frame_free(&d->tmp);
    av_frame_free(&d->frame);
    av_packet_free(&d->pkt);
    avcodec_free_context(&d->ctx);
    free(d);
}

void constellation_h264_flush(ConstellationH264 *d) {
    if (!d || !d->ctx) return;
    avcodec_flush_buffers(d->ctx);
}

// Returns: 1 = frame decoded, 0 = need more data, <0 = error.
// fmt: 0 = planar YUV420P/YUVJ420P, 1 = semi-planar NV12.
int constellation_h264_decode(
    ConstellationH264 *d,
    const uint8_t *data,
    int len,
    const uint8_t **y,
    const uint8_t **u,
    const uint8_t **v,
    int *w,
    int *h,
    int *sy,
    int *su,
    int *sv,
    int *fmt,
    char *err,
    size_t err_len
) {
    if (!d || !data || len <= 0) {
        set_err(err, err_len, "Invalid H.264 packet", 0);
        return -1;
    }
    av_packet_unref(d->pkt);
    int r = av_new_packet(d->pkt, len);
    if (r < 0) {
        set_err(err, err_len, "Packet alloc failed", r);
        return -1;
    }
    memcpy(d->pkt->data, data, (size_t)len);

    r = avcodec_send_packet(d->ctx, d->pkt);
    av_packet_unref(d->pkt);
    if (r < 0 && r != AVERROR(EAGAIN)) {
        set_err(err, err_len, "H.264 send_packet failed", r);
        return -1;
    }

    int got = 0;
    for (;;) {
        av_frame_unref(d->tmp);
        r = avcodec_receive_frame(d->ctx, d->tmp);
        if (r == AVERROR(EAGAIN) || r == AVERROR_EOF) {
            break;
        }
        if (r < 0) {
            set_err(err, err_len, "H.264 receive_frame failed", r);
            return -1;
        }
        av_frame_unref(d->frame);
        av_frame_move_ref(d->frame, d->tmp);
        got = 1;
    }
    if (!got) return 0;

    int width = d->frame->width;
    int height = d->frame->height;
    int cw = (width + 1) / 2;
    if (width <= 0 || height <= 0 || !d->frame->data[0] || !d->frame->data[1] ||
        d->frame->linesize[0] < width) {
        set_err(err, err_len, "Invalid decoded frame dimensions", 0);
        return -1;
    }

    if (d->frame->format == AV_PIX_FMT_YUV420P || d->frame->format == AV_PIX_FMT_YUVJ420P) {
        if (!d->frame->data[2] || d->frame->linesize[1] < cw || d->frame->linesize[2] < cw) {
            set_err(err, err_len, "Invalid YUV420P plane strides", 0);
            return -1;
        }
        *fmt = 0;
        *y = d->frame->data[0];
        *u = d->frame->data[1];
        *v = d->frame->data[2];
        *sy = d->frame->linesize[0];
        *su = d->frame->linesize[1];
        *sv = d->frame->linesize[2];
    } else if (d->frame->format == AV_PIX_FMT_NV12) {
        if (d->frame->linesize[1] < cw * 2) {
            set_err(err, err_len, "Invalid NV12 plane stride", 0);
            return -1;
        }
        *fmt = 1;
        *y = d->frame->data[0];
        *u = d->frame->data[1];
        *v = NULL;
        *sy = d->frame->linesize[0];
        *su = d->frame->linesize[1];
        *sv = 0;
    } else {
        snprintf(err, err_len, "Unsupported decoded pixel format (%d)", d->frame->format);
        return -1;
    }
    *w = width;
    *h = height;
    return 1;
}
