<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Model;

class Release extends Model
{
    protected $fillable = [
        'app',
        'platform',
        'channel',
        'version',
        'min_native',
        'sha256',
        'size',
        'mandatory',
        'notes',
        'published_at',
    ];

    protected $casts = [
        'mandatory' => 'boolean',
        'published_at' => 'datetime',
    ];
}
